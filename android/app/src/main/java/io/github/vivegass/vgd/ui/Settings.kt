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
import android.widget.Toast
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
import androidx.compose.material.icons.rounded.Language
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
import androidx.compose.runtime.mutableLongStateOf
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
import io.github.vivegass.vgd.I18n
import io.github.vivegass.vgd.T
import io.github.vivegass.vgd.tg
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
import io.github.vivegass.vgd.core.yandexStart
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

private val HEIGHTS = listOf(0 to T("Максимальное", "Max"), 2160 to "2160p (4K)", 1440 to "1440p", 1080 to "1080p", 720 to "720p", 480 to "480p")
private val MUSIC = listOf("best" to T("Как есть", "As is"), "mp3" to "MP3 320", "m4a" to "M4A", "flac" to "FLAC")

/** Источники звука (как accounts::SOURCES в ядре): ключ и название. */
private val SOURCES = listOf(
    "vk" to "VK",
    "yandex" to T("Яндекс Музыка", "Yandex Music"),
    "ytmusic" to "YouTube Music",
    "soundcloud" to "SoundCloud",
    "audius" to "Audius",
    "youtube" to "YouTube",
    "soulseek" to "Soulseek",
    "trackers" to T("Трекеры", "Trackers"),
    "deezer" to "Deezer",
    "hires" to "Hi-Res (Tidal/Qobuz)",
    "khinsider" to "KHInsider",
    "ia" to "Internet Archive",
    "netease" to "NetEase",
    "zvuk" to T("Звук", "Zvuk"),
    "bandcamp" to "Bandcamp",
    "hitmoz" to T("Hitmoz (MP3) — из коробки / только lossy", "Hitmoz (MP3) — ready to use / lossy only"),
    "telegram" to "Telegram",
)

/** Сервисы, у которых программа берёт только список треков (звук защищён): название, что даёт, сайт. */
private val LIST_ONLY = listOf(
    Triple("Spotify", T("Плейлисты и «Любимые треки» — ссылкой «Поделиться»", "Playlists and «Liked songs» — use the «Share» link"), "https://open.spotify.com/"),
    Triple("Deezer", T("Плейлисты и альбомы — ссылкой «Поделиться»", "Playlists and albums — use the «Share» link"), "https://www.deezer.com/"),
    Triple("Tidal", T("Треки и альбомы — ссылкой «Поделиться»", "Tracks and albums — use the «Share» link"), "https://tidal.com/"),
    Triple("Qobuz", T("Введите «исполнитель — название» или передайте список расширением", "Enter «artist — title» or send a list from the extension"), "https://www.qobuz.com/"),
    Triple(T("Звук", "Zvuk"), T("Свой токен (Настройки → Аккаунты) — FLAC и плейлисты по ссылке", "Your token (Settings → Accounts) — FLAC and playlists by link"), "https://zvuk.com/"),
    Triple("Splice", T("Название, BPM и тональность сэмпла; сами сэмплы — только в приложении Splice", "Sample name, BPM and key; audio — only in the Splice app"), "https://splice.com/sounds"),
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
    val ctx = LocalContext.current
    VgdScaffold(title = T("Настройки", "Settings"), bottomBar = nav) { inner ->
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
                    placeholder = T("Поиск по настройкам", "Search settings"),
                    singleLine = true,
                    leading = { Icon(Icons.Rounded.Search, contentDescription = null) },
                    trailing = if (query.isEmpty()) null else ({ IconButton(onClick = { query = "" }) { Icon(Icons.Rounded.Close, contentDescription = T("Очистить", "Clear")) } }),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                )
            }
            if (query.isEmpty()) item(key = "categories") {
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    listOf("all" to T("Все", "All"), "save" to T("Сохранение", "Saving"), "video" to T("Видео", "Video"), "music" to T("Музыка", "Music"), "accounts" to T("Аккаунты", "Accounts"), "system" to T("Система", "System")).forEach { (key, label) ->
                        FilterChip(selected = category == key, onClick = { category = key }, label = { Text(label) })
                    }
                }
            }
            if (o == null) {
                item { Text(T("Загружаю…", "Loading…"), modifier = Modifier.padding(24.dp)) }
                return@LazyColumn
            }
            if (shown("save")) item(key = "save") {
                Group(T("Сохранение", "Saving")) {
                    nav(T("Папка", "Folder"), value = shortPath(o.optString("out_dir")), icon = Icons.Rounded.Folder, tint = Tint.BLUE) { h.pickFolder() }
                    toggle(T("Плейлисты и каналы целиком", "Full playlists and channels"), o.optBoolean("playlist", true), icon = Icons.Rounded.PlaylistPlay, tint = Tint.PURPLE) { v -> save { it.put("playlist", v) } }
                    toggle(T("Раскладывать по папкам", "Sort into folders"), o.optBoolean("sort"), T("Тема / Канал", "Category / channel"), Icons.Rounded.FolderSpecial, Tint.ORANGE) { v -> save { it.put("sort", v) } }
                    nav(T("Разложить папку", "Organize folder"), subtitle = T("По «Тема / Канал» — сначала покажу план", "By «Category / channel» — preview the moves first"), icon = Icons.Rounded.AutoFixHigh, tint = Tint.INDIGO) { h.sortFolder() }
                    nav(T("Категории", "Categories"), subtitle = T("Ключевые слова тем", "Category keywords"), icon = Icons.Rounded.Category, tint = Tint.ORANGE) { h.topics() }
                    toggle(T("Файл «_откуда скачано.txt»", "«_откуда скачано.txt» report"), o.optBoolean("source_log", true), T("Ссылки рядом с файлами", "Save source links alongside files"), Icons.Rounded.Description, Tint.GRAY) { v -> save { it.put("source_log", v) } }
                }
            }
            if (shown("video")) item(key = "video") {
                val h264 = o.optString("edit", "none") == "h264"
                Group(T("Видео", "Video"), footer = T("H.264 MP4 + AAC для After Effects и Premiere: VP9, AV1 и Opus они не открывают. ProRes на телефоне не делаем — медленно, телефон греется.", "H.264 MP4 + AAC for After Effects and Premiere: They can't open VP9, AV1 or Opus. ProRes isn't available on mobile — it's slow, and it heats up the phone.")) {
                    nav(T("Качество видео", "Video quality"), value = HEIGHTS.firstOrNull { it.first == o.optInt("max_height") }?.second ?: "${o.optInt("max_height")}p", icon = Icons.Rounded.HighQuality, tint = Tint.RED) { sheet = "height" }
                    custom("Кадров в секунду fps частота") {
                        val fps = listOf(0, 60, 30, 24)
                        Column {
                            KitRow(T("Кадров в секунду", "Frame rate"), subtitle = T("Если такой частоты нет — пересчёт", "Re-encode if unavailable — to this frame rate"), icon = Icons.Rounded.SlowMotionVideo, tint = Tint.ORANGE)
                            KitSegmented(
                                listOf(T("Макс.", "Max."), "60", "30", "24"),
                                fps.indexOf(o.optInt("max_fps")).coerceAtLeast(0),
                                { i -> save { it.put("max_fps", fps[i]) } },
                                Modifier.padding(start = rowPad(), end = rowPad(), bottom = 12.dp),
                            )
                        }
                    }
                    toggle(T("Копия H.264", "H.264 copy"), h264, icon = Icons.Rounded.Movie, tint = Tint.PINK) { v -> save { it.put("edit", if (v) "h264" else "none") } }
                    toggle(T("Вместо оригинала", "Replace original"), o.optBoolean("edit_replace"), T("MKV не остаётся", "Don't keep the MKV"), Icons.Rounded.SwapHoriz, Tint.ORANGE, enabled = h264) { v -> save { it.put("edit_replace", v) } }
                    toggle(T("Субтитры", "Subtitles"), o.optBoolean("subs"), o.optString("sub_langs", "ru,en").replace(",", ", "), Icons.Rounded.Subtitles, Tint.GRAY) { v -> save { it.put("subs", v) } }
                    toggle(T("Обложка рядом с видео", "Save thumbnail next to video"), o.optBoolean("thumbnail", true), icon = Icons.Rounded.Image, tint = Tint.TEAL) { v -> save { it.put("thumbnail", v) } }
                    toggle(T("Вырезать спонсорские вставки", "Cut sponsored segments"), o.optBoolean("sponsorblock"), "SponsorBlock", Icons.Rounded.ContentCut, Tint.GREEN) { v -> save { it.put("sponsorblock", v) } }
                    toggle(T("Разбивать по главам", "Split by chapter"), o.optBoolean("split_chapters"), icon = Icons.Rounded.ViewAgenda, tint = Tint.INDIGO) { v -> save { it.put("split_chapters", v) } }
                }
            }
            if (shown("music")) item(key = "music") {
                val replace = !o.optBoolean("music_no_replace")
                val footer = if (o.optBoolean("custom_source_priority")) {
                    T("Свой порядок — истина в последней инстанции: источники используются строго сверху вниз, выключенные пропускаются, аккаунты и P2P автоматически не поднимаются.", "Custom order takes precedence — sources are tried from top to bottom: Disabled sources are skipped, signed-in accounts stay put, and P2P doesn't move up automatically.")
                } else {
                    T("В автоматическом режиме сервисы с входом идут первыми; Soulseek и трекеры поднимаются для «Как есть» и FLAC.", "In auto mode signed-in services go first; Soulseek and trackers move up for «As is» and FLAC.")
                }
                Group(T("Музыка и источники", "Music and sources"), footer = footer) {
                    nav(T("Формат", "Format"), value = MUSIC.firstOrNull { it.first == o.optString("music_format", "best") }?.second ?: T("Как есть", "As is"), icon = Icons.Rounded.MusicNote, tint = Tint.PINK) { sheet = "music" }
                    custom("Свой порядок источников порядок источник отключение deezer arl токен flac netease music_u звук zvuk " + SOURCES.joinToString(" ") { "${it.first} ${it.second}" }) {
                        SourcePriorityCard(o, env, readiness, ::save)
                    }
                    toggle(T("Номер трека в имени файла", "Track number in filename"), o.optBoolean("music_numbers", true), icon = Icons.Rounded.FormatListNumbered, tint = Tint.BLUE) { v -> save { it.put("music_numbers", v) } }
                    toggle(T("Тексты песен", "Lyrics"), o.optBoolean("lyrics"), T("LRCLIB, с таймингом — .lrc рядом", "LRCLIB, synced lyrics — save a .lrc alongside the file"), Icons.Rounded.Lyrics, Tint.TEAL) { v -> save { it.put("lyrics", v) } }
                    toggle(T("Искать замену недоступным", "Find replacements"), replace, T("На YouTube Music, SoundCloud и других", "On YouTube Music, SoundCloud and other services"), Icons.Rounded.FindReplace, Tint.ORANGE) { v -> save { it.put("music_no_replace", !v) } }
                    toggle(T("Замены — в отдельную папку", "Replacements — separate folder"), o.optBoolean("music_replace_dir"), "«_из других мест»", Icons.Rounded.DriveFileMove, Tint.GRAY, enabled = replace) { v -> save { it.put("music_replace_dir", v) } }
                    toggle(T("Проверять замену по звуку", "Verify replacement audio"), o.optBoolean("music_verify", true), T("Сравнение с образцом Deezer", "Compare with the Deezer reference"), Icons.Rounded.GraphicEq, Tint.PURPLE) { v -> save { it.put("music_verify", v) } }
                    toggle(T("Отсеивать фейковый FLAC", "Reject fake lossless"), o.optBoolean("music_anti_fake_flac", true), T("Проверка спектра против апскейла из MP3", "Checks the spectrum for audio upscaled from MP3"), Icons.Rounded.GraphicEq, Tint.GREEN) { v -> save { it.put("music_anti_fake_flac", v) } }
                }
            }
            if (shown("accounts")) item(key = "accounts") {
                val footer = if (o.optBoolean("custom_source_priority")) {
                    T("При своём порядке приоритет задаёт только список источников. Пароли программа не видит: вход — на страницах самих сервисов.", "With a custom order only the source list sets priority. The app never sees your passwords: You're signing in to the services directly — on their own pages.")
                } else {
                    T("Где вы вошли — оттуда звук берётся первым и в лучшем качестве (при формате «Как есть»). Пароли программа не видит: вход — на страницах самих сервисов.", "Signed-in services are tried first — at the best quality available (when the format is «As is»). The app never sees your passwords: You're signing in to the services directly — on their own pages.")
                }
                Group(T("Аккаунты", "Accounts"), footer = footer) {
                    nav(tg(ctx, "telegram_settings_title"), subtitle = tg(ctx, "telegram_settings_description"), icon = Icons.Rounded.Cloud, tint = Tint.BLUE) { sheet = "telegram" }
                    custom("? какие аккаунты нужны гид шпаргалка источники") {
                        Row(Modifier.fillMaxWidth().padding(horizontal = rowPad(), vertical = 10.dp)) {
                            KitButton(T("? Какие аккаунты нужны", "? Which accounts do I need"), { guide = true }, kind = Btn.TONAL)
                        }
                    }
                    nav(
                        "VK",
                        value = if (env.vkLogged) T("Вход выполнен", "Signed in") else T("Войти", "Sign in"),
                        subtitle = T("Быстрый вход через VK ID или по паролю", "Quick sign-in with VK ID or your password"),
                        icon = Icons.Rounded.People,
                        tint = Tint.BLUE,
                    ) { sheet = "vk" }
                    nav(
                        T("Яндекс Музыка", "Yandex Music"),
                        value = if (env.yaLogged) T("Вход выполнен", "Signed in") else T("Войти в Яндекс", "Yandex sign-in"),
                        subtitle = if (env.yaLogged) T("Звук прямо с Яндекса и поиск замены", "Direct audio and replacement search on Yandex") else T("Код устройства: пароль программа не видит", "Device code: The app never sees your password"),
                        icon = Icons.Rounded.Album,
                        tint = Tint.YELLOW,
                    ) {
                        h.yandex()
                    }
                    if (env.yaLogged) {
                        toggle(T("Звук прямо с Яндекса", "Direct Yandex audio"), o.optBoolean("yandex_acc"), T("FLAC и поиск замены там", "FLAC and replacement search on Yandex")) { v -> save { it.put("yandex_acc", v) } }
                    }
                    nav(
                        T("YouTube и YouTube Music", "YouTube and YouTube Music"),
                        value = if (env.ytLogged) T("Вход выполнен", "Signed in") else if (env.hasCookies) T("Куки есть", "Cookies set") else T("Без входа", "Signed out"),
                        subtitle = T("Premium — AAC 256 в музыке; 18+ и закрытые видео", "Premium — AAC 256 for music; access to 18+ and private videos"),
                        icon = Icons.Rounded.SmartDisplay,
                        tint = Tint.RED,
                    ) { sheet = "youtube" }
                    if (env.ytLogged) {
                        toggle(T("Музыка от аккаунта YouTube", "YouTube account for music"), o.optBoolean("ytm_acc"), T("С Premium — AAC 256 kbps, поиск там первым", "With Premium — AAC 256 kbps, search here first")) { v -> save { it.put("ytm_acc", v) } }
                    }
                    nav(
                        "SoundCloud",
                        value = if (env.scLogged) T("Выйти", "Sign out") else T("Войти", "Sign in"),
                        subtitle = T("Go+ — AAC 256 и полные треки Go+", "Go+ — AAC 256 and full Go+ tracks"),
                        icon = Icons.Rounded.Cloud,
                        tint = Tint.ORANGE,
                    ) { h.soundcloud() }
                    if (env.scLogged) {
                        toggle(T("Музыка от аккаунта SoundCloud", "SoundCloud account for music"), o.optBoolean("sc_acc"), T("Поиск там первым", "Search here first")) { v -> save { it.put("sc_acc", v) } }
                    }
                    nav(
                        "Bandcamp",
                        value = if (env.bcLogged) T("Выйти", "Sign out") else T("Войти", "Sign in"),
                        subtitle = T("Прямой FLAC бесплатных ($0) и купленных релизов", "Direct FLAC from free ($0) and purchased releases"),
                        icon = Icons.Rounded.Album,
                        tint = Tint.TEAL,
                    ) { h.bandcamp() }
                    nav(
                        "Soulseek",
                        value = if (o.optString("slsk_username").isNotBlank() && o.optString("slsk_password").isNotEmpty()) T("Настроен", "Set up") else T("Нужен вход", "Sign-in needed"),
                        subtitle = T("P2P: отдельные FLAC-треки; magnet работает и без входа", "P2P: individual FLAC tracks; magnet links work without signing in"),
                        icon = Icons.Rounded.People,
                        tint = Tint.GRAY,
                    ) { sheet = "soulseek" }
                    nav(
                        "Deezer (ARL)",
                        value = if (o.optString("deezer_arl").isNotBlank()) T("Задан", "Set") else T("Не задан", "Not set"),
                        subtitle = T("Токен своего аккаунта: FLAC вместо MP3 320", "Your account token: FLAC instead of MP3 320"),
                        icon = Icons.Rounded.Key,
                        tint = Tint.PURPLE,
                    ) { sheet = "deezer_arl" }
                    nav(
                        "NetEase (MUSIC_U)",
                        value = if (o.optString("netease_music_u").isNotBlank()) T("Задана", "Set") else T("Не задана", "Not set"),
                        subtitle = T("Cookie используется только в официальном API NetEase; готовность также зависит от настроенного пула шлюзов", "The cookie is used only with the official NetEase API; readiness can also come from a configured gateway pool"),
                        icon = Icons.Rounded.Key,
                        tint = Tint.RED,
                    ) { sheet = "netease_music_u" }
                    nav(
                        "KHInsider",
                        value = when (env.khiState) {
                            "ready" -> T("Активен", "Active")
                            "expired" -> T("Нужно обновить", "Update needed")
                            else -> T("Не пройдена", "Unverified")
                        },
                        subtitle = T("Осты игр: FLAC/MP3 с khinsider.com — после проверки Cloudflare в окне входа", "Game soundtracks: FLAC/MP3 from khinsider.com — complete the Cloudflare check in the sign-in window first"),
                        icon = Icons.Rounded.MusicNote,
                        tint = Tint.PURPLE,
                    ) { h.khinsider() }
                    nav(
                        T("Звук (токен)", "Zvuk (token)"),
                        value = if (o.optString("zvuk_token").isNotBlank()) T("Задан", "Set") else T("Не задан", "Not set"),
                        subtitle = T("x-auth-token своего аккаунта: прямой FLAC без DRM", "Your account's x-auth-token: direct FLAC without DRM"),
                        icon = Icons.Rounded.Key,
                        tint = Tint.BLUE,
                    ) { sheet = "zvuk_token" }
                    nav(
                        T("P2P через SOCKS", "P2P over SOCKS"),
                        value = if (o.optString("p2p_socks").isNotBlank()) T("Задан", "Set") else T("Напрямую", "Direct"),
                        subtitle = T("Прокси для P2P: обходит резку peer-протокола провайдером", "Proxy for P2P: Keeps your ISP from blocking peer traffic"),
                        icon = Icons.Rounded.VpnKey,
                        tint = Tint.GRAY,
                    ) { sheet = "p2p_socks" }
                    custom("Прокси для сервисов режим прокси весь трафик напрямую по доменам youtube") {
                        val modes = listOf("auto_selective", "global", "direct")
                        Column {
                            KitRow(
                                T("Прокси для сервисов", "Proxy for services"),
                                T("YouTube — через прокси; Soulseek-пиеры и российские сервисы — напрямую", "YouTube — via proxy; Soulseek peers and Russian services — direct"),
                                Icons.Rounded.VpnKey,
                                Tint.BLUE,
                            )
                            KitSegmented(
                                listOf(T("Авто по доменам", "By domain"), T("Весь трафик", "All traffic"), T("Напрямую", "Direct")),
                                modes.indexOf(o.optString("proxy_mode", "auto_selective").ifEmpty { "auto_selective" }).coerceAtLeast(0),
                                { i -> save { it.put("proxy_mode", modes[i]) } },
                                Modifier.padding(start = rowPad(), end = rowPad(), bottom = 12.dp),
                            )
                        }
                    }
                    nav(
                        "Torznab (Prowlarr/Jackett)",
                        value = if (o.optString("torznab_url").isNotBlank()) T("Задан", "Set") else T("Не задан", "Not set"),
                        subtitle = T("Поиск FLAC на приватных трекерах через Prowlarr или Jackett", "Find FLAC on private trackers through Prowlarr or Jackett"),
                        icon = Icons.Rounded.Cloud,
                        tint = Tint.TEAL,
                    ) { sheet = "torznab" }
                    toggle(
                        T("Искать в DHT (Bitsearch)", "Search DHT (Bitsearch)"),
                        o.optBoolean("dht_fallback_enabled"),
                        T("Тихий fallback после трекеров: медленнее, ошибки — пусто", "Background fallback after trackers: Slower search, failures are silent — no results on error"),
                        icon = Icons.Rounded.Search,
                        tint = Tint.GRAY,
                    ) { v -> save { it.put("dht_fallback_enabled", v) } }
                    nav(
                        T("Компьютер по сети", "PC bridge"),
                        value = when {
                            io.github.vivegass.vgd.Lan.paired(o) ->
                                o.optString("lan_device_name").ifBlank { T("пк", "PC") }
                            else -> T("Подключить", "Connect")
                        },
                        subtitle = T("«Скачать на пк» из «Поделиться» и куки аккаунтов пк — по Wi-Fi, после QR", "«Download to PC» from «Share» and PC account cookies — over Wi-Fi, after QR pairing"),
                        icon = Icons.Rounded.Computer,
                        tint = Tint.BLUE,
                    ) { sheet = "lan" }
                }
            }
            if (shown("accounts")) item(key = "account-lists") {
                val expanded = listsOpen || query.isNotEmpty()
                Group(footer = if (expanded && query.isEmpty()) T("Звук этих сервисов защищён — программа находит тот же трек в источниках выше. Поделитесь плейлистом или треком, и названия возьмутся автоматически.", "These services protect their audio — the app finds the same tracks on the sources above. Share a playlist or track, and the titles are picked up automatically.") else null) {
                    custom("Только списки треков Spotify Deezer Tidal Qobuz Звук Splice " + LIST_ONLY.joinToString(" ") { "${it.first} ${it.second}" }) {
                        Column {
                            KitRow(
                                T("Только списки треков (Spotify, Deezer и др.)", "Tracklists only (Spotify, Deezer etc.)"),
                                icon = Icons.Rounded.QueueMusic,
                                tint = Tint.GRAY,
                                divider = expanded,
                                onClick = { listsOpen = !listsOpen },
                            ) { Icon(if (expanded) Icons.Rounded.KeyboardArrowUp else Icons.Rounded.KeyboardArrowDown, contentDescription = if (expanded) T("Свернуть", "Collapse") else T("Развернуть", "Expand")) }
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
                    colors == Palette.WALLPAPER -> T("Из обоев", "From wallpaper")
                    colors.startsWith(Palette.THEME_PREFIX) -> env.themes.firstOrNull { it.first == colors.removePrefix(Palette.THEME_PREFIX) }?.second ?: T("Тема с ПК", "PC theme")
                    else -> T("Как в стиле", "Match style")
                }
                Group(T("Оформление", "Appearance")) {
                    // Язык интерфейса: применяется сразу, без перезапуска и без остановки DownloadService.
                    custom("язык language интерфейс interface русский russian english localization системный system") {
                        Column {
                            KitRow(
                                T("Язык", "Language"),
                                subtitle = T("Системный — по языку телефона", "System follows your phone language"),
                                icon = Icons.Rounded.Language,
                                tint = Tint.BLUE,
                            )
                            // «Русский» и «English» всегда на родном языке: переключатель легко найти обратно.
                            val languages = listOf(
                                "system" to T("Системный", "System"),
                                "ru" to "Русский",
                                "en" to "English",
                            )
                            KitSegmented(
                                languages.map { it.second },
                                languages.indexOfFirst { it.first == I18n.choice() }.coerceAtLeast(0),
                                { i ->
                                    I18n.set(ctx, languages[i].first)
                                    rev++ // перерисовать экран на новом языке в том же кадре
                                },
                                Modifier.padding(start = rowPad(), end = rowPad(), bottom = 12.dp),
                            )
                        }
                    }
                    nav(
                        T("Стиль", "Style"),
                        value = if (style == Style.AUTO) T("По марке (${Style.label(Style.brandStyle())})", "Match phone brand (${Style.label(Style.brandStyle())})") else Style.label(style),
                        icon = Icons.Rounded.Palette,
                        tint = Tint.PURPLE,
                    ) { sheet = "style" }
                    nav(T("Цвета", "Colors"), value = colorsLabel, icon = Icons.Rounded.ColorLens, tint = Tint.PINK) { sheet = "colors" }
                }
            }
            if (shown("system")) item(key = "phone") {
                Group(T("Телефон", "Phone")) {
                    nav(
                        T("Не оптимизировать батарею", "Disable battery optimization"),
                        value = if (env.battery) T("Готово", "Done") else null,
                        subtitle = if (env.battery) T("Система не остановит долгие загрузки", "Android won't stop long downloads") else T("Чтобы система не останавливала долгие загрузки", "Keeps Android from stopping long downloads"),
                        icon = Icons.Rounded.BatteryChargingFull,
                        tint = Tint.GREEN,
                        enabled = !env.battery,
                    ) { h.battery() }
                }
            }
            if (shown("system")) item(key = "update") {
                val ust by io.github.vivegass.vgd.Updater.state.collectAsState()
                Group(T("Обновления", "Updates"), footer = T("С GitHub (общий релиз с ПК), файл сверяется по SHA-256. Ставится поверх, если APK подписан тем же ключом.", "From GitHub (same release as PC), verified with SHA-256. To install over the current version, the APK must use the same signing key.")) {
                    nav(
                        T("Проверить обновления", "Check for updates"),
                        value = when (val u = ust) {
                            is io.github.vivegass.vgd.Updater.State.Checking -> T("Проверяю…", "Checking…")
                            is io.github.vivegass.vgd.Updater.State.Latest -> T("Последняя версия", "Up to date")
                            is io.github.vivegass.vgd.Updater.State.Found -> T("Есть ${u.info.version}", "${u.info.version} available")
                            is io.github.vivegass.vgd.Updater.State.Downloading -> T("Скачиваю…", "Downloading…")
                            is io.github.vivegass.vgd.Updater.State.Error -> T("Ошибка", "Error")
                            else -> T("Версия ${env.appVersion}", "Version ${env.appVersion}")
                        },
                        subtitle = (ust as? io.github.vivegass.vgd.Updater.State.Error)?.message,
                        icon = Icons.Rounded.SystemUpdate,
                        tint = Tint.BLUE,
                    ) { h.checkUpdate() }
                    toggle(T("Проверять автоматически", "Check automatically"), env.updAuto, T("Раз в 6 часов", "Every 6 hours"), icon = Icons.Rounded.Schedule, tint = Tint.GREEN) { h.updatePrefs(it, env.updBeta) }
                    toggle(T("Бета-версии", "Beta releases"), env.updBeta, T("Предлагать предварительные выпуски", "Include preview releases"), icon = Icons.Rounded.Science, tint = Tint.ORANGE) { h.updatePrefs(env.updAuto, it) }
                    toggle(
                        T("Экономия мобильного трафика", "Save mobile data"),
                        o.optBoolean("mobile_data_saver", true),
                        T("Обновления не качаются по мобильному интернету и точке доступа — откладываются до Wi-Fi", "Skip updates on mobile data and hotspots — wait for Wi-Fi"),
                        icon = Icons.Rounded.CloudDownload,
                        tint = Tint.PURPLE,
                    ) { v -> save { it.put("mobile_data_saver", v) } }
                }
            }
            if (shown("system")) item(key = "ytdlp") {
                Group("yt-dlp", footer = T("YouTube регулярно ломает старые версии yt-dlp — если видео перестали качаться, обновите.", "YouTube regularly breaks older yt-dlp versions — if videos stop downloading, update yt-dlp.")) {
                    nav(if (env.updating) T("Обновляю…", "Updating…") else T("Обновить yt-dlp", "Update yt-dlp"), value = env.ytdlp, icon = Icons.Rounded.SystemUpdate, tint = Tint.BLUE, enabled = !env.updating) { h.updateYtdlp() }
                    nav(if (env.checking) T("Проверяю…", "Checking…") else T("Проверка", "Run check"), subtitle = T("yt-dlp, ffmpeg, форматы YouTube — результат в «Журнале»", "yt-dlp, ffmpeg, YouTube formats — results in «Log»"), icon = Icons.Rounded.FactCheck, tint = Tint.GREEN, enabled = !env.checking) { h.check() }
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
            T("Качество видео", "Video quality"),
            HEIGHTS.map { Choice(it.first.toString(), it.second, if (it.first == 0) T("Лучшее, что есть у ролика", "Best quality, as provided by the source") else null) },
            obj.optInt("max_height").toString(),
            onSelect = { k -> save { it.put("max_height", k.toInt()) }; sheet = null },
            onDismiss = { sheet = null },
        )
        "music" -> ChoiceSheet(
            T("Формат музыки", "Audio format"),
            MUSIC.map {
                Choice(it.first, it.second, when (it.first) {
                    "best" -> T("Без перекодирования (обычно Opus или M4A)", "No re-encoding (usually Opus or M4A)")
                    "flac" -> T("Только из lossless-источников; lossy остаётся в исходном формате без пережатия", "Lossless sources only; lossy files keep their original format without re-encoding")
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
            hint = T("Cookie используется только в официальном API NetEase и не гарантирует доступ к треку или формату. Источник готов, если задана cookie или пул шлюзов. Свой пул задаётся через VGD_NETEASE_GATEWAYS и применяется после перезапуска.", "The cookie is used only with the official NetEase API and does not guarantee access to a track or format. The source is configured when a cookie or gateway pool is set. Set your own pool with VGD_NETEASE_GATEWAYS; it takes effect after restarting."),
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
            title = T("Звук (токен)", "Zvuk (token)"),
            hint = T("x-auth-token своего аккаунта: без него источник «Звук» пропускается, с ним — прямой FLAC без DRM и свои плейлисты по ссылке. Взять: zvuk.com → войти → F12 → Network → любой запрос → заголовок x-auth-token", "Your account's x-auth-token: without it «Zvuk» is skipped, with it — download FLAC without DRM or access your playlist links. To get it: zvuk.com → sign in → F12 → Network → any request → x-auth-token header"),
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
            T("Стиль", "Style"),
            listOf(Choice(Style.AUTO, T("По марке телефона", "Match phone brand"), "${Style.brandName()}: ${Style.label(Style.brandStyle())}")) +
                Style.ALL.map { k -> Choice(k, Style.label(k), Style.hint(k)) { StylePreview(k, dark) } },
            style,
            onSelect = { onStyle(it); sheet = null },
            onDismiss = { sheet = null },
        )
        "colors" -> ChoiceSheet(
            T("Цвета", "Colors"),
            buildList {
                add(Choice(Palette.AUTO, T("Как в стиле", "Match style"), T("Material You — из обоев, у марок — фирменные", "Material You — colors from your wallpaper, brand styles — their own palettes")))
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) add(Choice(Palette.WALLPAPER, T("Из обоев", "From wallpaper"), T("Material You для любого стиля", "Material You with any style")))
                env.themes.forEach { (k, name, c) -> add(Choice(Palette.THEME_PREFIX + k, name, T("Тема с ПК", "PC theme")) { Swatch(c) }) }
            },
            colors,
            onSelect = { onColors(it); sheet = null },
            onDismiss = { sheet = null },
        )
        "vk" -> ChoiceSheet(
            T("Вход в VK", "Sign in to VK"),
            buildList {
                add(Choice("app", T("Быстрый вход через VK ID", "Quick sign-in with VK ID"), T("Через приложение VK на телефоне", "Uses the VK app on your phone")))
                add(Choice("web", T("Войти по номеру или QR", "Use phone number or QR"), T("Страница входа m.vk.com", "Sign-in page at m.vk.com")))
                if (env.vkLogged) add(Choice("logout", T("Выйти из аккаунта", "Sign out")))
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
                add(Choice("login", T("Быстрый вход через Google", "Quick sign-in with Google"), T("Введите почту и нажмите «Да» в уведомлении на телефоне", "Enter your email and tap «Yes» in the prompt on your phone")))
                add(Choice("file", T("Выбрать cookies.txt", "Pick cookies.txt"), T("Выгрузите на ПК расширением «Get cookies.txt»", "Export on your PC with the «Get cookies.txt» extension")))
                if (env.hasCookies || env.ytLogged) add(Choice("clear", T("Убрать куки", "Clear cookies")))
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

    if (sheet == "telegram") {
        TelegramSettingsSheet(onDismiss = { sheet = null }, onSaved = { values ->
            save { target ->
                listOf("telegram_channels_enabled", "telegram_bot_enabled", "telegram_custom_channels", "telegram_api_id", "telegram_api_hash").forEach { key -> target.put(key, values.opt(key)) }
            }
        })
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
            onTelegramSaved = { values ->
                save { target ->
                    listOf("telegram_channels_enabled", "telegram_bot_enabled", "telegram_custom_channels", "telegram_api_id", "telegram_api_hash").forEach { key -> target.put(key, values.opt(key)) }
                }
            },
        )
    }
}
/** Единая карточка порядка: плавное перетаскивание пальцем с цельной M3-плашкой и сохранением по отпусканию. */
@Composable
private fun SourcePriorityCard(
    o: JSONObject,
    env: SettingsEnv,
    readiness: io.github.vivegass.vgd.core.ReadinessInfo?,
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
        // Настройка (cookie или пул) и формат — независимые условия участия.
        "netease" to (readiness?.netease == true),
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
            T("Свой порядок источников", "Custom source order"),
            T("Удерживайте строку и перетаскивайте; выключенные источники пропускаются", "Touch and hold a row to drag it; disabled sources are skipped"),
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
                            !sourceEnabled -> T("Отключён", "Off")
                            key == "soulseek" && !soulseek -> T("Без логина пропускается", "Sign-in needed")
                            p2p && !lossless -> T("Только «Как есть» и FLAC", "«As is» and FLAC only")
                            key == "netease" && readiness?.netease != true -> T("Нужна настройка", "Needs setup")
                            (key == "hires" || key == "ia" || key == "netease" || key == "bandcamp") && !lossless -> T("Только lossless", "Lossless only")
                            key == "zvuk" && !lossless -> T("Только lossless", "Lossless only")
                            key == "zvuk" && !zvukToken -> T("Нужен токен", "Token needed")
                            // Hitmoz — только lossy: в FLAC-проходах пропускается
                            key == "hitmoz" && lossless -> T("Только lossy", "Lossy only")
                            active[key] == true -> T("Доступен", "Available")
                            key == "vk" || key == "yandex" -> T("Без входа пропускается", "Sign-in needed")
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
                    T("Логин и пароль нужны для поиска отдельных FLAC-треков. Без них продолжают работать трекеры и magnet-ссылки. После смены учётных данных перезапустите приложение.", "Username and password are needed to find individual FLAC tracks. Trackers and magnet links still work without them. Restart the app after updating your credentials."),
                    style = MaterialTheme.typography.bodySmall,
                )
                KitTextField(username, { username = it }, T("Логин", "Username"), singleLine = true)
                androidx.compose.material3.OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(T("Пароль", "Password")) },
                    singleLine = true,
                    visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation(),
                )
                KitTextField(portText, { portText = it.filter(Char::isDigit).take(5) }, T("Входящий порт", "Incoming port"), singleLine = true)
                Text(
                    if (validPort) T("0 — выбрать свободный порт автоматически", "0 — pick a free port automatically") else T("Порт должен быть от 0 до 65535", "Port must be between 0 and 65535"),
                    color = if (validPort) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        },
        confirmButton = {
            KitButton(
                T("Сохранить", "Save"),
                { onSave(username.trim(), password, port ?: 0) },
                kind = Btn.TEXT,
                enabled = validPort,
            )
        },
        dismissButton = { KitButton(T("Отмена", "Cancel"), onDismiss, kind = Btn.TEXT) },
    )
}

/** Единственный вход в Яндекс Музыку: код устройства (ya.ru/device), поллинг и обратный отсчёт кода. */
@Composable
private fun YandexLoginDialog(onLoggedIn: () -> Unit, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    var code by remember { mutableStateOf<String?>(null) }
    var url by remember { mutableStateOf("https://ya.ru/device") }
    var status by remember { mutableStateOf(T("Получаю код…", "Getting code…")) }
    var expiresAt by remember { mutableLongStateOf(0L) }
    var remainSec by remember { mutableIntStateOf(-1) }
    // Обратный отсчёт кода: подпись живёт, пока код не подтверждён и не истёк.
    LaunchedEffect(expiresAt) {
        if (expiresAt > 0L) {
            while (true) {
                remainSec = ((expiresAt - System.currentTimeMillis() + 999) / 1000).toInt().coerceAtLeast(0)
                if (remainSec <= 0) break
                delay(500)
            }
        }
    }
    LaunchedEffect(Unit) {
        withContext(Dispatchers.IO) {
            try {
                val d = yandexStart()
                code = d.userCode
                url = d.url
                expiresAt = System.currentTimeMillis() + d.expiresIn.toLong() * 1000
                status = T("Введите код на ya.ru/device", "Enter the code at ya.ru/device")
                val end = expiresAt
                while (System.currentTimeMillis() < end) {
                    delay(d.interval.toLong() * 1000)
                    if (yandexPoll(d.deviceCode)) {
                        onLoggedIn()
                        return@withContext
                    }
                }
                status = T("Время на вход вышло — попробуйте ещё раз", "Sign-in timed out — try again")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                status = T("Ошибка: ${e.text()}", "Error: ${e.text()}")
            }
        }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(T("Яндекс Музыка", "Yandex Music")) },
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
                if (remainSec >= 0) {
                    Text(
                        "код действует ещё ${remainSec / 60}:${"%02d".format(remainSec % 60)}",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        },
        confirmButton = {
            KitButton(
                T("Скопировать и открыть ya.ru/device", "Copy and open ya.ru/device"),
                {
                    code?.let { c ->
                        (ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager)
                            .setPrimaryClip(ClipData.newPlainText(T("код яндекса", "Yandex code"), c))
                        runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
                    }
                },
                kind = Btn.TEXT,
                enabled = code != null,
            )
        },
        dismissButton = { KitButton(T("Закрыть", "Close"), onDismiss, kind = Btn.TEXT) },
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
                    T("Токен своего аккаунта Deezer: с ним Deezer отдаёт FLAC. Взять: deezer.com → войти → F12 → Application → Cookies → arl", "Your Deezer account token: Allows Deezer to serve FLAC. To get it: deezer.com → sign in → F12 → Application → Cookies → arl"),
                    style = MaterialTheme.typography.bodySmall,
                )
                KitTextField(arl, { arl = it }, "ARL (192 hex)", singleLine = true)
            }
        },
        confirmButton = { KitButton(T("Сохранить", "Save"), { onSave(arl) }, kind = Btn.TEXT) },
        dismissButton = {
            Row {
                KitButton(T("Очистить", "Clear"), onClear, kind = Btn.TEXT)
                KitButton(T("Отмена", "Cancel"), onDismiss, kind = Btn.TEXT)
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
                KitTextField(token, { token = it }, T("токен", "Token"), singleLine = true)
            }
        },
        confirmButton = { KitButton(T("Сохранить", "Save"), { onSave(token) }, kind = Btn.TEXT) },
        dismissButton = {
            Row {
                KitButton(T("Очистить", "Clear"), onClear, kind = Btn.TEXT)
                KitButton(T("Отмена", "Cancel"), onDismiss, kind = Btn.TEXT)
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
        title = { Text(T("P2P через SOCKS", "P2P over SOCKS")) },
        text = {
            Column(
                Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    T("Прокси для P2P-трафика (Soulseek + BitTorrent): прячет peer-рукопожатия от провайдера. Укажите адрес локального прокси вашего VPN-приложения — обычно 127.0.0.1:10808 (порт смотрите в настройках Happ/v2rayNG, SOCKS, не HTTP). Пустое поле — работает напрямую. Применяется после перезапуска приложения.", "Proxy for P2P traffic (Soulseek + BitTorrent): Hides peer handshakes from your ISP. Enter your VPN app's local proxy address — usually 127.0.0.1:10808 (check the port in Happ/v2rayNG settings, use SOCKS, not HTTP). Leave blank — connect directly. Takes effect after restarting the app."),
                    style = MaterialTheme.typography.bodySmall,
                )
                KitTextField(socks, { socks = it }, "127.0.0.1:10808", singleLine = true)
                Text(
                    T("Формат: host:port или socks5://логин:пароль@host:port. На ПК пустое поле ищет прокси автоматически.", "Format: host:port or socks5://логин:пароль@host:port. On PC leaving this blank finds the proxy automatically."),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        },
        confirmButton = { KitButton(T("Сохранить", "Save"), { onSave(socks) }, kind = Btn.TEXT) },
        dismissButton = {
            Row {
                KitButton(T("Очистить", "Clear"), onClear, kind = Btn.TEXT)
                KitButton(T("Отмена", "Cancel"), onDismiss, kind = Btn.TEXT)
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
                T("Проверено: ", "Checked: ") + io.github.vivegass.vgd.core.torznabCheck(u, key.trim())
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
                    T("Адреса API индексаторов: Prowlarr (/api/v1/search) или Jackett (/api). Несколько — через запятую или с новой строки. Ключ — общий apikey; пусто, если ключ уже внутри адреса.", "Indexer API endpoints: Prowlarr (/api/v1/search) or Jackett (/api). For multiple endpoints — use commas or newlines. One apikey — for all endpoints; leave blank, if the key is already in the URL."),
                    style = MaterialTheme.typography.bodySmall,
                )
                KitTextField(url, { url = it }, T("Адрес Torznab", "Torznab URL"), singleLine = true)
                androidx.compose.material3.OutlinedTextField(
                    value = key,
                    onValueChange = { key = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(T("Ключ (apikey)", "Key (apikey)")) },
                    singleLine = true,
                    visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation(),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    KitButton(if (checking) T("Проверяю…", "Checking…") else T("Проверить", "Check"), { check() }, kind = Btn.TEXT, enabled = !checking && url.isNotBlank())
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
        confirmButton = { KitButton(T("Сохранить", "Save"), { onSave(url, key) }, kind = Btn.TEXT) },
        dismissButton = {
            Row {
                KitButton(T("Очистить", "Clear"), onClear, kind = Btn.TEXT)
                KitButton(T("Отмена", "Cancel"), onDismiss, kind = Btn.TEXT)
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
        title = {
            Text(
                if (paired) T(
                    "Компьютер: ${o.optString("lan_device_name").ifBlank { "пк" }}",
                    "Computer: ${o.optString("lan_device_name").ifBlank { "PC" }}",
                ) else T("Компьютер по сети", "PC bridge"),
            )
        },
        text = {
            Column(
                Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (paired && !manual) {
                    Text(
                        T("Пк: ${io.github.vivegass.vgd.Lan.base(o)}\\nКуки аккаунтов и секретные настройки пк можно забрать на телефон, телефон может отправлять ему ссылки из «Поделиться».", "PC: ${io.github.vivegass.vgd.Lan.base(o)}\\nCopy account cookies and private settings from the PC to your phone, or send links to the PC from «Share»."),
                        style = MaterialTheme.typography.bodySmall,
                    )
                    KitRow(T("Забрать аккаунты с пк", "Import PC accounts"), subtitle = T("YouTube, SoundCloud, Bandcamp, Яндекс, ARL, Soulseek, прокси", "YouTube, SoundCloud, Bandcamp, Yandex, ARL, Soulseek, proxies"), icon = Icons.Rounded.CloudDownload, tint = Tint.BLUE, nav = true, onClick = onSync)
                    KitRow(T("Подключить другой пк", "Switch PC"), icon = Icons.Rounded.QrCodeScanner, tint = Tint.GRAY, nav = true, onClick = { manual = true })
                    KitRow(T("Отключить", "Disconnect"), icon = Icons.Rounded.LinkOff, tint = Tint.RED, nav = true, onClick = onUnpair)
                } else {
                    Text(
                        T("На пк откройте «Настройки → аккаунты и доступ → мост с телефоном», включите «приём с телефона» и покажите QR.", "On your PC open «settings → accounts → phone bridge», turn on «receive from phone» and show the QR code."),
                        style = MaterialTheme.typography.bodySmall,
                    )
                    KitRow(T("Сканировать QR", "Scan QR"), icon = Icons.Rounded.QrCodeScanner, tint = Tint.BLUE, nav = true, onClick = onScan)
                    KitTextField(base, { base = it }, T("Адрес пк (192.168.1.5:38517)", "PC address (192.168.1.5:38517)"), singleLine = true)
                    KitTextField(code, { code = it }, T("Одноразовый код с пк", "One-time PC code"), singleLine = true)
                    Text(
                        T("На ПК нажмите «копировать код» и вставьте ссылку целиком.", "On the PC, select «copy code» and paste the full link."),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        },
        confirmButton = {
            if (manual) {
                KitButton(T("Спариться", "Pair"), { onManual(base.trim(), code.trim()) }, kind = Btn.TEXT, enabled = base.isNotBlank() && code.isNotBlank())
            }
        },
        dismissButton = { KitButton(T("Закрыть", "Close"), onDismiss, kind = Btn.TEXT) },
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
    // вход в Яндекс Музыку: единственный диалог с кодом устройства и поллингом
    var yaLoginOpen by remember { mutableStateOf(false) }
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
                    ytdlp = ytdlpVersion() ?: T("не найден", "Not found"),
                    yaLogged = runCatching { yandexLoggedIn() }.getOrDefault(false),
                    ytLogged = runCatching { accountLoggedIn("youtube") }.getOrDefault(false),
                    scLogged = runCatching { accountLoggedIn("soundcloud") }.getOrDefault(false),
                    bcLogged = runCatching { accountLoggedIn("bandcamp") }.getOrDefault(false),
                    khiState = khiStateNow(),
                    themes = themes,
                    version = T("Very Good Downloader для Android ${BuildConfig.VERSION_NAME} · ядро ${io.github.vivegass.vgd.core.version()}\\n${ctx.packageName}", "Very Good Downloader for Android ${BuildConfig.VERSION_NAME} · core ${io.github.vivegass.vgd.core.version()}\\n${ctx.packageName}"),
                )
            } catch (e: Throwable) {
                env = env.copy(ytdlp = T("ошибка: ${e.text()}", "Error: ${e.text()}"))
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
    val settingsWrites = remember { kotlinx.coroutines.sync.Mutex() }
    fun saveNow(change: (JSONObject) -> Unit) {
        val o = json ?: return
        change(o)
        val snapshot = o.toString()
        scope.launch {
            settingsWrites.lock()
            try {
                withContext(Dispatchers.IO) {
                    saveSettingsJson(snapshot)
                    Vgd.coreOrNull()?.reloadSettings()
                    readiness = io.github.vivegass.vgd.core.sourcesReadiness()
                }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Throwable) {
                Vgd.addLog(T("Ошибка: настройки: ", "Error: settings: ") + e.text())
            } finally {
                settingsWrites.unlock()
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
    /** Критично после LAN-синка: перечитать настройки и готовность из ядра в Compose state,
     *  чтобы галочки/токены/порядок обновились на экране сразу, без перезапуска. */
    suspend fun refreshSettingsFromCore() {
        withContext(Dispatchers.IO) {
            runCatching {
                json = JSONObject(settingsJson())
                readiness = runCatching { io.github.vivegass.vgd.core.sourcesReadiness() }.getOrNull()
                env = accounts().copy(
                    yaLogged = runCatching { yandexLoggedIn() }.getOrDefault(false),
                    vkLogged = VkAgent.loggedIn(),
                    khiState = khiStateNow(),
                )
            }
        }
    }
    suspend fun showLanToast(msg: String) {
        withContext(Dispatchers.Main) { Toast.makeText(ctx, msg, Toast.LENGTH_LONG).show() }
    }
    // Deep link из системной камеры (MainActivity) уже применил синк на диск — освежаем экран.
    val settingsTick by Vgd.settingsTick.collectAsState()
    LaunchedEffect(settingsTick) {
        if (settingsTick > 0) refreshSettingsFromCore()
    }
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
            Vgd.addLog(T("YouTube: cookies.txt загружен", "YouTube: cookies.txt loaded") + if (env.ytLogged) T(" — вход для музыки тоже", " — music sign-in too") else "")
        } catch (e: Exception) {
            Vgd.addLog(T("Ошибка: cookies.txt: ${e.text()}", "Error: cookies.txt: ${e.text()}"))
        }
    }
    // QR с пк (или ручной ввод): pair → тут же sync-bundle → применить настройки и файлы,
    // затем мгновенно перечитать ядро в Compose state и показать результат тостом.
    fun pairQr(qr: io.github.vivegass.vgd.Lan.Qr) {
        scope.launch(Dispatchers.IO) {
            io.github.vivegass.vgd.Lan.pairAndSyncCancellable(ctx, qr, qr.deviceName)
                .onSuccess { out ->
                    refreshSettingsFromCore()
                    val msg = T("Подключено к ${out.deviceName} · синхронизировано аккаунтов: ${out.accountFiles}", "Connected to ${out.deviceName} · accounts synced: ${out.accountFiles}")
                    Vgd.addLog(T("Мост с пк: $msg", "PC bridge: $msg"))
                    showLanToast(msg)
                }
                .onFailure { e ->
                    // Пара могла успеть сохраниться до упавшего синка — экран всё равно освежаем.
                    refreshSettingsFromCore()
                    val msg = e.text()
                    Vgd.addLog(T("Ошибка: мост с пк: $msg", "Error: PC bridge: $msg"))
                    showLanToast(msg)
                }
        }
    }
    fun lanPairNow(base: String, code: String) {
        val qr = io.github.vivegass.vgd.Lan.parseQr(code)
        val address = base.trim().removePrefix("https://").removeSuffix("/")
        val ip = qr?.ips?.firstOrNull { "$it:${qr.port}" == address }
        if (qr == null || ip == null) {
            scope.launch {
                showLanToast(T("Проверьте адрес и скопируйте новый код с ПК.", "Check the address and copy a new code from your PC."))
            }
            return
        }
        pairQr(qr.copy(ips = listOf(ip)))
    }
    val lanScan = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val text = r.data?.getStringExtra(io.github.vivegass.vgd.ScanActivity.RESULT_QR) ?: return@rememberLauncherForActivityResult
        val qr = io.github.vivegass.vgd.Lan.parseQr(text)
        if (qr != null) {
            pairQr(qr)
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
            yaLoginOpen = true
        }

        override fun updateYtdlp() {
            env = env.copy(updating = true)
            scope.launch(Dispatchers.IO) {
                val v = try {
                    io.github.vivegass.vgd.core.updateYtdlp()
                } catch (e: Throwable) {
                    Vgd.addLog(T("Ошибка: обновление yt-dlp: ${e.text()}", "Error: yt-dlp update: ${e.text()}"))
                    ytdlpVersion() ?: "?"
                }
                env = env.copy(updating = false, ytdlp = v)
            }
        }

        override fun check() {
            env = env.copy(checking = true)
            scope.launch(Dispatchers.IO) {
                Vgd.addLog(T("Проверка: ролик 240p (Me at the zoo) и ролик 4K (Big Buck Bunny)…", "Testing: 240p video (Me at the zoo) and 4K video (Big Buck Bunny)…"))
                try {
                    Vgd.core()
                    for (url in listOf("https://www.youtube.com/watch?v=jNQXAC9IVRw", "https://www.youtube.com/watch?v=aqz-KE-bpKQ")) {
                        Vgd.addLog("— $url")
                        io.github.vivegass.vgd.core.diagnose(url).forEach { Vgd.addLog(it) }
                    }
                } catch (e: Throwable) {
                    Vgd.addLog(T("Ошибка: проверка: ${e.text()}", "Error: Check failed: ${e.text()}"))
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
                        Vgd.addLog(T("Разложить: в корне папки нет неразложенных видео, скачанных программой.", "Organize: In the top-level folder, there are no unsorted videos from this app."))
                        null
                    }
                } catch (e: Throwable) {
                    Vgd.addLog(T("Ошибка: разложить: ${e.text()}", "Error: Organize: ${e.text()}"))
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
            it.put("lan_cert_pin", "")
        }

        override fun lanSync() {
            val o = json
            scope.launch(Dispatchers.IO) {
                if (!io.github.vivegass.vgd.Lan.paired(o)) {
                    Vgd.addLog(T("Мост с пк: не настроен", "PC bridge: Not set up"))
                    return@launch
                }
                val base = io.github.vivegass.vgd.Lan.base(o)
                io.github.vivegass.vgd.Lan.syncBundle(base, o!!.optString("lan_paired_token"))
                    .onSuccess { payload ->
                        val files = io.github.vivegass.vgd.Lan.applyBundle(ctx, payload)
                        refreshSettingsFromCore()
                        val msg = "Подключено к ${o.optString("lan_device_name").ifBlank { "ПК" }} · синхронизировано аккаунтов: $files"
                        Vgd.addLog(T("Мост с пк: $msg", "PC bridge: $msg"))
                        showLanToast(msg)
                    }
                    .onFailure { e ->
                        val raw = e.text()
                        val msg = if (raw.contains("пк не отвечает")) io.github.vivegass.vgd.Lan.unreachableHint(base) else raw
                        Vgd.addLog(T("Ошибка: мост с пк: $msg", "Error: PC bridge: $msg"))
                        showLanToast(msg)
                    }
            }
        }
    }
    SettingsContent(json, env, handler, style, colors, onStyle, onColors, nav, readiness)
    plan?.let { p -> SortDialog(p, json?.optString("out_dir").orEmpty()) { plan = null } }
    if (topicsOpen) TopicsDialog { topicsOpen = false }
    if (yaLoginOpen) {
        YandexLoginDialog(
            onLoggedIn = {
                yaLoginOpen = false
                env = env.copy(yaLogged = true)
                saveNow { it.put("yandex_acc", true) }
            },
            onDismiss = { yaLoginOpen = false },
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
        title = { Text(T("Разложить ${p.size} файл(ов)?", "Organize ${p.size} file(s)?")) },
        text = {
            Column(Modifier.heightIn(max = 360.dp).verticalScroll(rememberScrollState())) {
                p.take(200).forEach { m ->
                    Text(File(m.from).name + " → " + m.to.removePrefix(root).trimStart('/'), style = MaterialTheme.typography.bodySmall)
                }
            }
        },
        confirmButton = {
            KitButton(T("Разложить", "organize"), {
                onClose()
                scope.launch(Dispatchers.IO) { Vgd.addLog(T("Разложено файлов: ${sortApply(p)}", "Files organized: ${sortApply(p)}")) }
            }, kind = Btn.TEXT)
        },
        dismissButton = { KitButton(T("Отмена", "Cancel"), onClose, kind = Btn.TEXT) },
    )
}

// ---------- категории (topics.json) ----------

@Composable
private fun TopicsDialog(onClose: () -> Unit) {
    var rows by remember { mutableStateOf(runCatching { topics() }.getOrDefault(emptyList()).map { it.name to it.keywords.joinToString(", ") }) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(T("Категории", "Categories")) },
        text = {
            Column(Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(T("Тема видео — по ключевым словам (название ×3, плейлист ×4, теги, ник канала). Выше — важнее.", "Video categories — based on keywords (title ×3, playlist ×4, tags, channel handle). Higher on the list — higher priority."), style = MaterialTheme.typography.bodySmall)
                rows.forEachIndexed { i, (name, kw) ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            KitTextField(name, { v -> rows = rows.toMutableList().also { it[i] = v to kw } }, T("Название", "Name"), singleLine = true)
                            KitTextField(kw, { v -> rows = rows.toMutableList().also { it[i] = name to v } }, T("Ключевые слова через запятую", "Comma-separated keywords"))
                        }
                        IconButton(onClick = { rows = rows.toMutableList().also { it.removeAt(i) } }) { Icon(Icons.Rounded.Close, contentDescription = T("Убрать", "Remove")) }
                    }
                }
                Row {
                    KitButton(T("Добавить", "Add"), { rows = rows + ("" to "") }, kind = Btn.TEXT)
                    KitButton(T("Как было", "Reset"), { rows = defaultTopics().map { it.name to it.keywords.joinToString(", ") } }, kind = Btn.TEXT)
                }
            }
        },
        confirmButton = {
            KitButton(T("Сохранить", "Save"), {
                try {
                    saveTopics(rows.map { (n, k) -> Topic(n, k.split(',').map { it.trim() }.filter { it.isNotEmpty() }) })
                } catch (e: Throwable) {
                    Vgd.addLog("Ошибка: категории: ${e.text()}")
                }
                onClose()
            }, kind = Btn.TEXT)
        },
        dismissButton = { KitButton(T("Отмена", "Cancel"), onClose, kind = Btn.TEXT) },
    )
}

/** Строка-переключатель вне группы (подписки). */
@Composable
internal fun Toggle(label: String, value: Boolean, onChange: (Boolean) -> Unit) {
    var v by remember(value) { mutableStateOf(value) }
    KitRow(label, onClick = { v = !v; onChange(v) }) { KitSwitch(v) }
}

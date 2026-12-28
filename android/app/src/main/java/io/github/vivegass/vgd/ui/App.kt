@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.vivegass.vgd.ui

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Subscriptions
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Subscriptions
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.SystemUpdate
import androidx.compose.material.icons.rounded.IosShare
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import io.github.vivegass.vgd.DownloadService
import io.github.vivegass.vgd.T
import io.github.vivegass.vgd.LoginActivity
import io.github.vivegass.vgd.ScanActivity
import io.github.vivegass.vgd.Updater
import io.github.vivegass.vgd.Vgd
import io.github.vivegass.vgd.core.JobInfo
import io.github.vivegass.vgd.core.JobState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

// ---------- каркас ----------

private enum class Page { Download, Subs, Log, Settings }

@Composable
fun App(style: String, colors: String, onStyle: (String) -> Unit, onColors: (String) -> Unit) {
    var page by rememberSaveable { mutableIntStateOf(0) }
    val jobs by Vgd.jobs.collectAsState()
    val active = jobs.count { it.state == JobState.QUEUED || it.state == JobState.RUNNING }
    val nav: @Composable () -> Unit = { MainNav(page, active) { page = it } }
    key(page) {
        when (Page.entries[page]) {
            Page.Download -> DownloadScreen(nav) { page = 3 }
            Page.Subs -> SubsScreen(nav)
            Page.Log -> LogScreen(nav)
            Page.Settings -> SettingsScreen(nav, style, colors, onStyle, onColors)
        }
    }
}

@Composable
fun MainNav(page: Int, active: Int, onSelect: (Int) -> Unit) {
    VgdNavBar(
        listOf(
            NavItem(T("Скачать", "Download"), Icons.Outlined.Download, Icons.Filled.Download, active),
            NavItem(T("Подписки", "Subscriptions"), Icons.Outlined.Subscriptions, Icons.Filled.Subscriptions),
            NavItem(T("Журнал", "Log"), Icons.Outlined.Description, Icons.Filled.Description),
            NavItem(T("Настройки", "Settings"), Icons.Outlined.Settings, Icons.Filled.Settings),
        ),
        page,
        onSelect,
    )
}

/** Отступ карточек от краёв (у HyperOS списки во всю ширину, а карточки — с полями). */
@Composable
internal fun cardPad(): Dp = LocalVgdStyle.current.hPad.coerceAtLeast(12.dp)

// ---------- действия с очередью ----------

/** Что экран «Скачать» делает с очередью (на телефоне — ядро; в скриншот-тестах — ничего). */
interface QueueActions {
    fun add(urls: List<String>, optsJson: String)
    fun pause(id: ULong)
    fun resume(id: ULong)
    fun retry(id: ULong)
    /** отменить идущую / ждущую и убрать карточку */
    fun remove(id: ULong, active: Boolean)
    fun reorder(ids: List<ULong>)
    fun pauseAll()
    fun resumeAll()
    fun clearDone()
}

class CoreActions(private val ctx: Context) : QueueActions {
    override fun add(urls: List<String>, optsJson: String) = urls.forEach { Vgd.addWith(ctx, it, optsJson) }
    override fun pause(id: ULong) = act { it.pause(id) }
    override fun resume(id: ULong) {
        DownloadService.start(ctx)
        act { it.resume(id) }
    }
    override fun retry(id: ULong) {
        DownloadService.start(ctx)
        act { it.retry(id) }
    }
    override fun remove(id: ULong, active: Boolean) = act { c ->
        if (active) c.cancel(id)
        c.remove(id)
    }
    override fun reorder(ids: List<ULong>) = act { it.reorder(ids) }
    override fun pauseAll() = act { it.pauseAll() }
    override fun resumeAll() {
        DownloadService.start(ctx)
        act { it.resumeAll() }
    }
    override fun clearDone() = act { it.clearDone() }
}

/** Действие с очередью — не в главной нити (ядро могло ещё распаковываться). */
internal fun act(f: (io.github.vivegass.vgd.core.Core) -> Unit) {
    Thread {
        try {
            f(Vgd.core())
        } catch (e: Throwable) {
            Vgd.addLog(T("Ошибка: $e", "Error: $e"))
        }
    }.start()
}

// ---------- «Скачать» ----------

private fun hasAllFiles(ctx: Context): Boolean =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) Environment.isExternalStorageManager()
    else ContextCompat.checkSelfPermission(ctx, Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED

@Composable
private fun DownloadScreen(
    nav: @Composable () -> Unit,
    onGoAccounts: (String) -> Unit = {},
) {
    val ctx = LocalContext.current
    val jobs by Vgd.jobs.collectAsState()
    val ready by Vgd.ready.collectAsState()
    val waiting = jobs.any { it.state == JobState.PAUSED && it.stage == "wait" }
    LaunchedEffect(waiting) {
        while (waiting) {
            kotlinx.coroutines.delay(1000)
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { Vgd.refreshWaits() }
        }
    }
    var allFiles by remember { mutableStateOf(hasAllFiles(ctx)) }
    LifecycleResumeEffect(Unit) {
        allFiles = hasAllFiles(ctx)
        onPauseOrDispose { }
    }
    val notifPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    val storagePerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allFiles = hasAllFiles(ctx) }
    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) notifPerm.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
    val presets = remember {
        runCatching {
            val a = JSONObject(io.github.vivegass.vgd.core.settingsJson()).optJSONArray("presets")
            (0 until (a?.length() ?: 0)).map { a!!.getJSONObject(it).optString("name") }.filter { it.isNotEmpty() }
        }.getOrDefault(emptyList())
    }
    // Настройки главного экрана (режим, пресет, высота, шпаргалка) — как пресеты: прочитать при входе на экран.
    val sc = remember {
        runCatching { JSONObject(io.github.vivegass.vgd.core.settingsJson()) }.getOrDefault(JSONObject())
    }
    // Готовность источников для шпаргалки — в IO-потоке при возобновлении экрана (как lanPc).
    var readiness by remember { mutableStateOf<io.github.vivegass.vgd.core.ReadinessInfo?>(null) }
    LifecycleResumeEffect(Unit) {
        Thread {
            readiness = runCatching { io.github.vivegass.vgd.core.sourcesReadiness() }.getOrNull()
        }.start()
        onPauseOrDispose { }
    }
    /** Сохранить поле главного экрана в settings.json и перечитать его в ядре (паттерн subscribe()). */
    fun saveSettings(change: (JSONObject) -> Unit) {
        Thread {
            runCatching {
                val o = JSONObject(io.github.vivegass.vgd.core.settingsJson())
                change(o)
                io.github.vivegass.vgd.core.saveSettingsJson(o.toString())
                Vgd.coreOrNull()?.reloadSettings()
            }.onFailure { Vgd.addLog(T("Ошибка: настройки: ", "Error: settings: ") + it) }
        }.start()
    }
    val actions = remember { CoreActions(ctx.applicationContext) }
    // мост с пком настроен — показать кнопку «на пк» (перечитывается при возврате на экран)
    var lanPc by remember { mutableStateOf(false) }
    LifecycleResumeEffect(Unit) {
        lanPc = runCatching {
            io.github.vivegass.vgd.Lan.paired(JSONObject(io.github.vivegass.vgd.core.settingsJson()))
        }.getOrDefault(false)
        onPauseOrDispose { }
    }
    val update by Updater.state.collectAsState()
    LaunchedEffect(Unit) { Updater.restore() }
    DownloadContent(
        update = update,
        jobs = jobs,
        ready = ready,
        allFiles = allFiles,
        presets = presets,
        actions = actions,
        nav = nav,
        lanPc = lanPc,
        onToPc = { urls ->
            Thread {
                val o = runCatching { JSONObject(io.github.vivegass.vgd.core.settingsJson()) }.getOrNull()
                if (!io.github.vivegass.vgd.Lan.paired(o)) {
                    Vgd.addLog(T("Мост с пк: не настроен — подключите пк в настройках", "PC bridge: Not set up — connect a PC in settings"))
                } else {
                    val base = io.github.vivegass.vgd.Lan.base(o)
                    val token = o!!.optString("lan_paired_token")
                    for (u in urls) {
                        val err = io.github.vivegass.vgd.Lan.addToPc(base, token, u, o.optString("lan_cert_pin"))
                        Vgd.addLog(if (err == null) T("Мост с пк: ссылка отправлена на $base", "PC bridge: Link sent to $base") else T("Мост с пк: ", "PC bridge: ") + err)
                        if (err != null) {
                            android.os.Handler(android.os.Looper.getMainLooper()).post {
                                android.widget.Toast.makeText(ctx.applicationContext, err, android.widget.Toast.LENGTH_LONG).show()
                            }
                        }
                    }
                }
            }.start()
        },
        onAllFiles = {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val i = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + ctx.packageName))
                try {
                    ctx.startActivity(i)
                } catch (_: Exception) {
                    ctx.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
                }
            } else {
                storagePerm.launch(Manifest.permission.WRITE_EXTERNAL_STORAGE)
            }
        },
        initialMode = sc.optString("main_mode"),
        initialHeight = sc.optInt("max_height", 0),
        musicPreset = sc.optString("music_preset", "high").ifEmpty { "high" },
        customPresetAvailable = sc.optBoolean("custom_source_priority") || sc.optString("music_preset") == "custom",
        initialMusicFileFormat = sc.optString("music_file_format", "auto").ifEmpty { "auto" },
        initialNoFlacAction = sc.optString("no_flac_action", "best_lossy").ifEmpty { "best_lossy" },
        initialLyricsLrc = sc.optBoolean("lyrics_lrc") || sc.optBoolean("lyrics"),
        initialVerifyAudio = sc.optBoolean("verify_audio", true),
        initialAllowVariants = sc.optBoolean("allow_variants"),
        initialPreferUncensored = sc.optBoolean("prefer_uncensored"),
        initialFolderLayout = sc.optString("music_folder_layout", "playlist").ifEmpty { "playlist" },
        initialGuideDismissed = sc.optBoolean("guide_dismissed"),
        readiness = readiness,
        onModeChange = { m -> saveSettings { it.put("main_mode", m) } },
        onMusicPresetChange = { k ->
            saveSettings {
                if (k == "custom") it.put("custom_source_priority", true)
                else {
                    it.put("custom_source_priority", false)
                    it.put("music_preset", k)
                }
            }
        },
        onHeightChange = { h -> saveSettings { it.put("max_height", h) } },
        onGuideDismissedChange = { saveSettings { it.put("guide_dismissed", true) } },
        onGoAccounts = onGoAccounts,
    )
}

/** Перетаскивание карточек очереди: долгое нажатие → тянуть; соседние карточки расступаются. */
private class DragDrop(val list: LazyListState, val onMove: (Long, Long) -> Unit) {
    var key by mutableStateOf<Long?>(null)
    var offset by mutableFloatStateOf(0f)

    fun start(y: Float): Boolean {
        val it = list.layoutInfo.visibleItemsInfo.firstOrNull { i -> i.key is Long && y.toInt() in i.offset..(i.offset + i.size) }
        key = it?.key as Long?
        offset = 0f
        return key != null
    }

    fun drag(dy: Float): Boolean {
        val k = key ?: return false
        offset += dy
        val items = list.layoutInfo.visibleItemsInfo
        val cur = items.firstOrNull { it.key == k } ?: return false
        val mid = cur.offset + offset + cur.size / 2f
        val target = items.firstOrNull { it.key is Long && it.key != k && mid.toInt() in it.offset..(it.offset + it.size) } ?: return false
        onMove(k, target.key as Long)
        offset += cur.offset - target.offset
        return true
    }

    fun end() {
        key = null
        offset = 0f
    }
}

@Composable
fun DownloadContent(
    jobs: List<JobInfo>,
    ready: String?,
    allFiles: Boolean,
    presets: List<String>,
    actions: QueueActions,
    nav: @Composable () -> Unit,
    onAllFiles: () -> Unit,
    initialText: String = "",
    initialAudio: Boolean = false,
    update: Updater.State = Updater.State.Idle,
    /** мост с пком настроен: кнопка «на пк» отправляет ссылки туда (скачать на телефоне тоже можно) */
    lanPc: Boolean = false,
    onToPc: (List<String>) -> Unit = {},
    /** режим: "" | "video" | "music" (пусто при initialAudio=true — музыка) */
    initialMode: String = "",
    /** глобальная настройка max_height: чип высоты сохраняет её в settings.json (как на пк) */
    initialHeight: Int = 0,
    musicPreset: String = "high", // high|medium|hi_res|custom
    customPresetAvailable: Boolean = false,
    /** черновик музыки — сидится из настроек при открытии экрана, сам их не меняет */
    initialMusicFileFormat: String = "auto",
    initialNoFlacAction: String = "best_lossy",
    initialLyricsLrc: Boolean = false,
    initialVerifyAudio: Boolean = true,
    initialAllowVariants: Boolean = false,
    initialPreferUncensored: Boolean = false,
    initialFolderLayout: String = "playlist",
    initialGuideDismissed: Boolean = false,
    readiness: io.github.vivegass.vgd.core.ReadinessInfo? = null,
    onModeChange: (String) -> Unit = {},
    onMusicPresetChange: (String) -> Unit = {},
    onHeightChange: (Int) -> Unit = {},
    onGuideDismissedChange: () -> Unit = {},
    /** ключ источника; обёртка переключает на вкладку Настроек */
    onGoAccounts: (String) -> Unit = {},
) {
    val ctx = LocalContext.current
    val st = LocalVgdStyle.current
    val pad = cardPad()
    var text by rememberSaveable { mutableStateOf(initialText) }
    // режим «Видео | Музыка»: initialAudio=true при пустом initialMode — музыка
    var mode by rememberSaveable {
        mutableStateOf(if (initialMode.isNotEmpty()) initialMode else if (initialAudio) "music" else "video")
    }
    // черновик музыки: только для ссылок, добавленных сейчас; глобальные настройки не меняет
    var mFormat by rememberSaveable {
        mutableStateOf(
            if (musicPreset == "hi_res" && initialMusicFileFormat in listOf("mp3", "opus")) "auto" else initialMusicFileFormat,
        )
    }
    var noFlac by rememberSaveable {
        mutableStateOf(if (musicPreset == "medium") "best_lossy" else initialNoFlacAction)
    }
    var lrc by rememberSaveable { mutableStateOf(initialLyricsLrc) }
    var verify by rememberSaveable { mutableStateOf(initialVerifyAudio) }
    var variants by rememberSaveable { mutableStateOf(initialAllowVariants) }
    var unc by rememberSaveable { mutableStateOf(initialPreferUncensored) }
    var folder by rememberSaveable { mutableStateOf(initialFolderLayout) }
    var showOpts by rememberSaveable { mutableStateOf(false) }
    var from by rememberSaveable { mutableStateOf("") }
    var to by rememberSaveable { mutableStateOf("") }
    var split by rememberSaveable { mutableStateOf(false) }
    var preset by rememberSaveable { mutableStateOf("") }
    var presetSheet by remember { mutableStateOf(false) }
    var shareHint by remember { mutableStateOf(false) }
    var height by rememberSaveable { mutableIntStateOf(initialHeight) }
    var mPreset by rememberSaveable { mutableStateOf(musicPreset) }
    var force by rememberSaveable { mutableStateOf(false) }
    var guideDismissed by rememberSaveable { mutableStateOf(initialGuideDismissed) }
    var guideOpen by rememberSaveable { mutableStateOf(false) }
    // лист дискографии (исполнитель из выбора по названию или ссылка на исполнителя)
    var disco by remember { mutableStateOf<DiscoReq?>(null) }
    val snack = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    var hidden by remember { mutableStateOf(setOf<ULong>()) }
    var order by remember { mutableStateOf<List<ULong>?>(null) }
    val haptic = LocalHapticFeedback.current
    val listState = rememberLazyListState()
    // лямбда перетаскивания живёт дольше одного кадра — берёт свежий список, а не тот, что был при создании
    val latestJobs by androidx.compose.runtime.rememberUpdatedState(jobs)
    val dd = remember(listState) {
        DragDrop(listState) { from, to ->
            val all = latestJobs.map { it.id }
            val cur = ((order ?: all).filter { it in all } + all.filter { it !in (order ?: all) }).toMutableList()
            val a = cur.indexOfFirst { it.toLong() == from }
            val b = cur.indexOfFirst { it.toLong() == to }
            if (a >= 0 && b >= 0) {
                cur.add(b, cur.removeAt(a))
                order = cur
            }
        }
    }
    // Появилась плашка обновления — показать её (список мог стоять на поле ссылки).
    val hasBanner = update is Updater.State.Found || update is Updater.State.Error || update is Updater.State.NeedPermission
    LaunchedEffect(hasBanner) { if (hasBanner && listState.firstVisibleItemIndex <= 1) listState.animateScrollToItem(0) }
    // Ядро прислало новый порядок — локальный больше не нужен.
    LaunchedEffect(jobs) { if (dd.key == null) order = null }
    val shown = (order?.let { o -> o.mapNotNull { id -> jobs.firstOrNull { it.id == id } } + jobs.filter { it.id !in o } } ?: jobs)
        .filter { it.id !in hidden }
    val active = jobs.count { it.state == JobState.QUEUED || it.state == JobState.RUNNING }

    /** Ввести/вставить текст и сразу увидеть, что это музыка: обратно в «Видео» не переключаем. */
    fun autoSwitchMusic(t: String) {
        if (mode != "video" || t.isBlank()) return
        if (runCatching { io.github.vivegass.vgd.core.detectMusicInput(t) }.getOrDefault(false)) {
            mode = "music"
            onModeChange("music")
        }
    }

    /** Смена пресета музыки: черновик поджимается под пресет (как clamp_to_preset на пк). */
    fun pickMusicPreset(k: String) {
        when (k) {
            "hi_res" -> {
                noFlac = "skip"
                if (mFormat == "mp3" || mFormat == "opus") mFormat = "auto"
            }
            "medium" -> {
                noFlac = "best_lossy"
                if (mFormat == "flac") mFormat = "auto"
            }
        }
        mPreset = k
        onMusicPresetChange(k)
    }

    fun opts() = if (mode == "music") {
        JSONObject()
            .put("audio_only", true)
            .put("music_preset", mPreset)
            .put("music_file_format", mFormat)
            .put("verify_audio", verify)
            .put("allow_variants", variants)
            .put("prefer_uncensored", unc)
            .put("music_folder_layout", folder)
            .put("lyrics_lrc", lrc)
            .put("split_tracks", split)
            .put("force_redownload", force)
            // «средний» сам знает, что делать без FLAC — ключ не кладём (как на пк)
            .let { if (mPreset != "medium") it.put("no_flac_action", noFlac) else it }
            .toString()
    } else {
        JSONObject()
            .put("audio_only", false)
            .put("from", from.trim())
            .put("to", to.trim())
            .put("split_tracks", split)
            .put("preset", preset)
            .put("force_redownload", force)
            .toString()
    }

    fun start() {
        // Ссылка на исполнителя — сначала выбрать, какие релизы качать.
        if (isArtistLink(text)) {
            disco = DiscoReq(null, text.trim(), T("Исполнитель", "Artist"), "")
            text = ""
            return
        }
        val urls = text.lines().map { it.trim() }.filter { it.isNotEmpty() }.mapNotNull { io.github.vivegass.vgd.core.extractUrlOrSearch(it) }
        actions.add(urls, opts())
        if (urls.isNotEmpty()) text = ""
    }

    /** Ссылки из поля (для «на пк») и очистка поля; null — там ничего годного нет. */
    fun toPcUrls(): List<String>? {
        val urls = text.lines().map { it.trim() }.filter { it.isNotEmpty() }.mapNotNull { io.github.vivegass.vgd.core.extractUrlOrSearch(it) }
        if (urls.isEmpty()) return null
        if (urls.any { !it.startsWith("https://", true) && !it.startsWith("http://", true) }) {
            scope.launch {
                snack.showSnackbar(T("На ПК можно отправить только ссылки HTTP и HTTPS.", "Only HTTP and HTTPS links can be sent to the PC."))
            }
            return null
        }
        text = ""
        return urls
    }

    /** Подписка на исполнителя: новые релизы будут качаться сами (как у подписок на каналы). */
    fun subscribe(url: String, name: String) {
        scope.launch {
            val saved = withContext(Dispatchers.IO) {
                runCatching {
                    val o = JSONObject(io.github.vivegass.vgd.core.settingsJson())
                    val a = o.optJSONArray("subscriptions") ?: org.json.JSONArray()
                    if ((0 until a.length()).none { a.getJSONObject(it).optString("url") == url }) {
                        a.put(JSONObject().put("url", url).put("name", name).put("audio_only", true).put("max_age_days", 0).put("seeded", false).put("last_check", 0))
                    }
                    o.put("subscriptions", a)
                    io.github.vivegass.vgd.core.saveSettingsJson(o.toString())
                    Vgd.coreOrNull()?.reloadSettings()
                }
            }
            saved.exceptionOrNull()?.let { e ->
                if (e is kotlinx.coroutines.CancellationException) throw e
                snack.showSnackbar(T("Ошибка: настройки: ", "Error: settings: ") + e.message.orEmpty())
                return@launch
            }
            io.github.vivegass.vgd.DownloadService.start(ctx)
            act { it.checkSubscriptions(url) }
            snack.showSnackbar(
                T(
                    "Подписка на «$name»: новые релизы будут качаться сами",
                    "Subscribed to «$name»: new releases will download automatically",
                )
            )
        }
    }

    fun remove(j: JobInfo) {
        hidden = hidden + j.id
        scope.launch {
            val r = snack.showSnackbar(T("Загрузка убрана из очереди", "Download removed from the queue"), actionLabel = T("Отменить", "Undo"), duration = SnackbarDuration.Short)
            if (r == SnackbarResult.ActionPerformed) {
                hidden = hidden - j.id
            } else {
                actions.remove(j.id, j.state == JobState.QUEUED || j.state == JobState.RUNNING || j.state == JobState.PAUSED)
            }
        }
    }

    VgdScaffold(
        title = T("Скачать", "Download"),
        subtitle = if (active > 0) T("Загрузок: $active", "Downloads: $active") else T("Видео и музыка по ссылке", "Download video and music by link"),
        bottomBar = nav,
        snackbar = snack,
    ) { inner ->
        LazyColumn(
            state = listState,
            contentPadding = PaddingValues(top = inner.calculateTopPadding() + 4.dp, bottom = inner.calculateBottomPadding() + 24.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            if (update !is Updater.State.Idle && update !is Updater.State.Latest && update !is Updater.State.Checking) {
                item(key = "update") { UpdateBanner(update) }
            }
            item(key = "input") {
                KitCard(Modifier.fillMaxWidth().padding(horizontal = pad)) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        // Режим: над полем ввода, чтобы на 360dp поле оставалось на всю ширину.
                        KitSegmented(listOf(T("Видео", "Video"), T("Музыка", "Music")), if (mode == "music") 1 else 0, onSelect = { i ->
                            mode = if (i == 1) "music" else "video"
                            onModeChange(mode)
                        })
                        KitTextField(
                            value = text,
                            onChange = { text = it; autoSwitchMusic(it) },
                            placeholder = if (mode == "music") T("Вставь ссылку, плейлист или название трека", "Paste a link, a playlist or a track name") else T("Вставь ссылку на видео или плейлист", "Paste a video or playlist link"),
                            minLines = 2,
                            trailing = {
                                IconButton(onClick = {
                                    val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                                    val t = cm.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(ctx)?.toString().orEmpty()
                                    if (t.isNotBlank()) {
                                        val newText = if (text.isBlank()) t.trim() else text.trimEnd() + "\n" + t.trim()
                                        text = newText
                                        autoSwitchMusic(newText)
                                    }
                                }) { Icon(Icons.Rounded.ContentPaste, contentDescription = T("Вставить", "Paste")) }
                            },
                        )
                        CatalogResults(
                            text,
                            onUrl = { u ->
                                actions.add(listOf(u), opts())
                                text = ""
                            },
                            onArtist = { disco = it },
                        )
                        // Полоса качества под полем: высоты видео или музыкальные пресеты.
                        if (mode == "music") {
                            val presetKeys = if (customPresetAvailable) listOf("high", "medium", "hi_res", "custom") else listOf("high", "medium", "hi_res")
                            KitSegmented(
                                listOf(T("Высокий", "High"), T("Средний", "Medium"), "Hi-Res") + if (customPresetAvailable) listOf(T("Свой", "Custom")) else emptyList(),
                                presetKeys.indexOf(mPreset),
                                onSelect = { i -> pickMusicPreset(presetKeys[i]) },
                            )
                            Text(
                                musicPresetCaption(mPreset),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            readiness?.takeIf { !guideDismissed }?.let { r ->
                                GuideBanner(r.readyCount.toInt(), r.totalCount.toInt(), onOpen = { guideOpen = true }, onDismiss = {
                                    guideDismissed = true
                                    onGuideDismissedChange()
                                })
                            } ?: GuideChip { guideOpen = true }
                        } else {
                            val heightOptions = listOf(0, 2160, 1440, 1080, 720)
                            KitSegmented(
                                listOf(T("Макс", "Max"), "4K", "1440p", "1080p", "720p"),
                                heightOptions.indexOf(height),
                                onSelect = { i ->
                                    height = heightOptions[i]
                                    onHeightChange(height)
                                },
                            )
                        }
                        if (showOpts) {
                            if (mode == "music") {
                                Text(T("Формат файла", "File format"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                val formatKeys = when (mPreset) {
                                    "hi_res" -> listOf("auto", "flac")
                                    "medium" -> listOf("auto", "mp3", "opus")
                                    else -> listOf("auto", "flac", "mp3", "opus")
                                }
                                KitSegmented(formatKeys.map { musicFormatLabel(it) }, formatKeys.indexOf(mFormat).coerceAtLeast(0), onSelect = { i ->
                                    mFormat = formatKeys[i]
                                })
                                if (mPreset == "medium") {
                                    // В «средний» потери не ищутся: строка честно неактивна (как на пк).
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Text(T("Если нет FLAC", "If no FLAC"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                        Spacer(Modifier.weight(1f))
                                        Text(
                                            T("как у пресета", "Preset default"),
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier
                                                .clip(RoundedCornerShape(6.dp))
                                                .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                                                .padding(horizontal = 8.dp, vertical = 3.dp),
                                        )
                                    }
                                } else {
                                    Text(T("Если нет FLAC", "If no FLAC"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    KitSegmented(listOf(T("Лучший lossy", "Best lossy"), T("Пропускать", "Skip")), if (noFlac == "skip") 1 else 0, onSelect = { i ->
                                        noFlac = if (i == 1) "skip" else "best_lossy"
                                    })
                                }
                                Text(T("Структура папки", "Folder layout"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                val folderKeys = listOf("playlist", "artist_album", "flat")
                                KitSegmented(
                                    listOf(T("Плейлист", "Playlist"), T("Артист/Альбом", "Artist/album"), T("В одну", "Flat")),
                                    folderKeys.indexOf(folder).coerceAtLeast(0),
                                    onSelect = { i -> folder = folderKeys[i] },
                                )
                                KitRow(
                                    T("Тексты песен (.lrc)", "Lyrics (.lrc)"),
                                    modifier = Modifier.clip(RoundedCornerShape(12.dp)),
                                    onClick = { lrc = !lrc },
                                ) { KitSwitch(lrc) }
                                KitRow(
                                    T("Микс → отдельные треки", "Mix → tracks"),
                                    subtitle = T("По главам или таймкодам в описании", "Uses chapters or timestamps in the description"),
                                    modifier = Modifier.clip(RoundedCornerShape(12.dp)),
                                    onClick = { split = !split },
                                ) { KitSwitch(split) }
                                KitRow(
                                    T("Проверка звука и спектра", "Audio & spectrum check"),
                                    modifier = Modifier.clip(RoundedCornerShape(12.dp)),
                                    onClick = { verify = !verify },
                                ) { KitSwitch(verify) }
                                KitRow(
                                    T("Фиты, ремиксы и каверы", "Feats, remixes & covers"),
                                    subtitle = T("Версии с feat/remix/cover не из запроса", "Unrequested feat/remix/cover versions"),
                                    modifier = Modifier.clip(RoundedCornerShape(12.dp)),
                                    onClick = { variants = !variants },
                                ) { KitSwitch(variants) }
                                KitRow(
                                    T("Оригинал без цензуры", "Uncensored original"),
                                    subtitle = T("Русские треки без запикиваний мата", "Russian tracks without bleeped swearing"),
                                    modifier = Modifier.clip(RoundedCornerShape(12.dp)),
                                    onClick = { unc = !unc },
                                ) { KitSwitch(unc) }
                                KitRow(
                                    T("Скачивать заново", "Re-download"),
                                    subtitle = T("Игнорирует архив и перезаписывает файл", "Ignores history and overwrites the file"),
                                    modifier = Modifier.clip(RoundedCornerShape(12.dp)),
                                    onClick = { force = !force },
                                ) { KitSwitch(force) }
                                Text(
                                    T("Действует на ссылки, добавленные сейчас", "Applies to the links added now, not future links"),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            } else {
                                Text(T("Фрагмент — пусто, чтобы целиком", "Clip — if blank, download the whole video"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    KitTextField(from, { from = it }, T("С 1:30", "From 1:30"), Modifier.weight(1f), singleLine = true)
                                    KitTextField(to, { to = it }, T("До 2:45", "To 2:45"), Modifier.weight(1f), singleLine = true)
                                }
                                KitRow(
                                    T("Микс или альбом → отдельные треки", "Mix or album → tracks"),
                                    subtitle = T("По главам или таймкодам в описании", "Uses chapters or timestamps in the description"),
                                    modifier = Modifier.clip(RoundedCornerShape(12.dp)),
                                    onClick = { split = !split },
                                ) { KitSwitch(split) }
                                if (presets.isNotEmpty()) {
                                    KitRow(T("Пресет", "Preset"), value = preset.ifEmpty { T("Обычные настройки", "Default settings") }, nav = true, onClick = { presetSheet = true })
                                }
                                KitRow(
                                    T("Скачивать заново", "Re-download"),
                                    subtitle = T("Игнорирует архив и перезаписывает файл", "Ignores history and overwrites the file"),
                                    modifier = Modifier.clip(RoundedCornerShape(12.dp)),
                                    onClick = { force = !force },
                                ) { KitSwitch(force) }
                            }
                        }
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            KitButton(if (showOpts) T("Скрыть", "Hide") else T("Параметры", "Options"), { showOpts = !showOpts }, kind = Btn.TEXT, icon = Icons.Rounded.Tune)
                            Spacer(Modifier.weight(1f))
                            if (lanPc) {
                                KitButton(T("На пк", "To PC"), {
                                    toPcUrls()?.let(onToPc)
                                }, kind = Btn.TEXT, icon = Icons.Rounded.Computer, enabled = text.isNotBlank())
                            }
                            KitButton(T("Скачать", "Download"), { start() }, icon = Icons.Rounded.Download, enabled = text.isNotBlank())
                        }
                    }
                }
            }
            if (!allFiles) {
                item(key = "files") {
                    Notice(T("Нужен «Доступ ко всем файлам»: видео сохраняются в Download/Very Good Downloader и раскладываются по папкам.", "«All files access» is required: videos are saved to Download/Very Good Downloader and organized into folders."), T("Разрешить", "Allow"), onAllFiles)
                }
            }
            when {
                ready == null -> item(key = "ready") {
                    Row(Modifier.padding(horizontal = pad + 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        KitProgress(null, Modifier.width(48.dp))
                        Spacer(Modifier.width(12.dp))
                        Text(T("Готовлю yt-dlp и ffmpeg — первый запуск занимает несколько секунд", "Setting up yt-dlp and ffmpeg — first launch takes a few seconds"), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
                ready.isNotEmpty() -> item(key = "ready") { Notice(T("Не удалось подготовить yt-dlp: $ready", "Couldn't set up yt-dlp: $ready"), null) {} }
            }
            if (jobs.isNotEmpty()) {
                item(key = "head") {
                    Box(Modifier.padding(horizontal = st.hPad.coerceAtLeast(4.dp) - 4.dp)) {
                        SectionHeader(T("Очередь", "Queue")) {
                            if (jobs.any { it.state == JobState.PAUSED && it.stage != "wait" }) {
                                KitButton(T("Продолжить всё", "Resume all"), { actions.resumeAll() }, kind = Btn.TEXT)
                            } else if (active > 0) {
                                KitButton(T("Пауза", "Paused"), { actions.pauseAll() }, kind = Btn.TEXT)
                            }
                            if (jobs.any { !it.isActive() }) {
                                KitButton(T("Убрать готовые", "Clear done"), { actions.clearDone() }, kind = Btn.TEXT)
                            }
                        }
                    }
                }
            } else {
                item(key = "empty") {
                    EmptyState(
                        Icons.Rounded.Download,
                        T("Здесь появятся загрузки", "Your downloads will appear here"),
                        T("Вставьте ссылку выше или в YouTube нажмите «Поделиться» → «VGD: скачать».", "Paste a link above or tap «Share» → «VGD: Download» in YouTube."),
                    ) { KitButton(T("Как скачивать в одно касание", "One-tap downloads"), { shareHint = true }, kind = Btn.TONAL, icon = Icons.Rounded.IosShare) }
                }
            }
            items(shown, key = { it.id.toLong() }) { j ->
                val lifted = dd.key == j.id.toLong()
                val key = j.id.toLong()
                Box(
                    // долгое нажатие на карточке → тянуть (на самой карточке: иначе жест забирает прокрутка списка)
                    Modifier.pointerInput(key) {
                        detectDragGesturesAfterLongPress(
                            onDragStart = {
                                dd.key = key
                                dd.offset = 0f
                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            },
                            onDrag = { change, amount ->
                                change.consume()
                                if (dd.drag(amount.y)) haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            },
                            onDragEnd = {
                                order?.let { actions.reorder(it) }
                                dd.end()
                            },
                            onDragCancel = { dd.end() },
                        )
                    }
                        .zIndex(if (lifted) 1f else 0f)
                        .graphicsLayer {
                            translationY = if (lifted) dd.offset else 0f
                            scaleX = if (lifted) 1.02f else 1f
                            scaleY = if (lifted) 1.02f else 1f
                        }
                        .then(if (lifted) Modifier else Modifier.animateItem()),
                ) {
                    SwipeToRemove(onRemove = { remove(j) }) {
                        JobCard(j, actions, lifted, onRemove = { remove(j) }, onMissing = {
                            scope.launch { snack.showSnackbar(T("Файл перемещён или удалён", "File moved or deleted")) }
                        })
                    }
                }
            }
            if (jobs.size > 1) {
                item(key = "hint") {
                    Text(
                        T("Порядок — перетащите карточку, удерживая её. Убрать — смахните влево.", "Reorder — touch and hold a card, then drag it. Remove — swipe left."),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = pad + 8.dp),
                    )
                }
            }
        }
    }
    if (presetSheet) {
        ChoiceSheet(
            T("Пресет", "Preset"),
            listOf(Choice("", T("Обычные настройки", "Default settings"))) + presets.map { Choice(it, it) },
            preset,
            onSelect = { preset = it; presetSheet = false },
            onDismiss = { presetSheet = false },
        )
    }
    if (shareHint) ShareHintDialog { shareHint = false }
    if (guideOpen) {
        MusicGuideSheet(
            readiness = readiness,
            onDismiss = { guideOpen = false },
            onVkLogin = { ctx.startActivity(LoginActivity.intent(ctx, LoginActivity.VK)) },
            onYandexLogin = { onGoAccounts("yandex") },
            onSoulseek = { onGoAccounts("soulseek") },
            onKhinsider = { ctx.startActivity(LoginActivity.intent(ctx, LoginActivity.KHINSIDER, LoginActivity.MODE_KHINSIDER)) },
            onBandcampZvuk = { onGoAccounts("bandcamp") },
            onTorznab = { onGoAccounts("torznab") },
            onScanQr = { ctx.startActivity(Intent(ctx, ScanActivity::class.java)) },
        )
    }
    disco?.let { req ->
        DiscoSheet(
            req,
            onDismiss = { disco = null },
            onDownload = { u ->
                actions.add(listOf(u), opts())
                disco = null
            },
            onSubscribe = { url, name ->
                subscribe(url, name)
                disco = null
            },
        )
    }
}

private fun JobInfo.isActive() = state == JobState.QUEUED || state == JobState.RUNNING || state == JobState.PAUSED

/** Подпись под музыкальными пресетами (одна строка). */
private fun musicPresetCaption(k: String): String = when (k) {
    "medium" -> T("Быстрый MP3/AAC/Opus без ожидания P2P", "Quick MP3/AAC/Opus without waiting for P2P")
    "hi_res" -> T("Турнир 24-bit Hi-Res со всех FLAC-сетей", "24-bit Hi-Res shootout across all FLAC sources")
    "custom" -> T("Свой порядок источников из настроек", "Custom source order from settings")
    else -> T("Честный FLAC · быстрый поиск с резервом", "Genuine FLAC · fast search with fallback")
}

/** Лейбл сегмента формата файла. */
private fun musicFormatLabel(k: String): String = when (k) {
    "flac" -> "FLAC"
    "mp3" -> "MP3"
    "opus" -> "Opus"
    else -> T("Авто", "Auto")
}

@Composable
private fun SwipeToRemove(onRemove: () -> Unit, content: @Composable () -> Unit) {
    val state = rememberSwipeToDismissBoxState()
    LaunchedEffect(state.currentValue) {
        if (state.currentValue == SwipeToDismissBoxValue.EndToStart) onRemove()
    }
    val pad = cardPad()
    SwipeToDismissBox(
        state = state,
        enableDismissFromStartToEnd = false,
        backgroundContent = {
            val c = MaterialTheme.colorScheme
            Box(
                Modifier.fillMaxSize().padding(horizontal = pad).clip(RoundedCornerShape(LocalVgdStyle.current.groupRadius)).background(c.errorContainer).padding(end = 24.dp),
                contentAlignment = Alignment.CenterEnd,
            ) { Icon(Icons.Rounded.Delete, contentDescription = T("Убрать", "Remove"), tint = c.onErrorContainer) }
        },
    ) { content() }
}

private fun stageName(s: String): String = when (s) {
    "queued" -> T("В очереди", "Queued")
    "info" -> T("Получаю сведения", "Getting info")
    "video" -> T("Видео", "Video")
    "audio" -> T("Звук", "Audio")
    "merge" -> T("Склеиваю", "Merging")
    "edit" -> T("Копия для монтажа", "Editing copy")
    "subs" -> T("Субтитры", "Subtitles")
    "wait" -> T("Жду связь", "Reconnecting")
    "done" -> T("Готово", "Done")
    "error" -> T("Ошибка", "Error")
    "cancel" -> T("Отменено", "Canceled")
    "paused" -> T("Пауза", "Paused")
    else -> s.replaceFirstChar { it.uppercase() }
}

/** «2/72» → «2 из 72»; «00:27» → «0:27». */
private fun itemOf(s: String) = s.split('/').takeIf { it.size == 2 }?.let { T("${it[0]} из ${it[1]}", "${it[0]} of ${it[1]}") } ?: s
private fun eta(s: String) = s.replace(Regex("^0+(\\d:)"), "$1").replace(Regex("^0(\\d)"), "$1")

/** Короткая строка статуса: «YouTube · 2 из 72 · 3.7 МБ · 166 КБ/с · 0:27». */
fun statusLine(j: JobInfo): String {
    val pf = platformOf(j.url, j.audioOnly)
    val parts = mutableListOf(pf.name)
    when (j.state) {
        JobState.QUEUED -> parts += T("В очереди", "Queued")
        JobState.PAUSED -> parts += if (j.stage == "wait") j.message else T("Пауза", "Paused")
        JobState.CANCELLED -> parts += T("Отменено", "Canceled")
        JobState.ERROR -> parts += T("Не скачалось", "Failed")
        JobState.DONE -> parts += j.message.ifEmpty { T("Готово", "Done") }.replaceFirstChar { it.uppercase() }
        JobState.RUNNING -> {
            if (j.item.isNotEmpty()) parts += itemOf(j.item)
            if ((j.stage == "video" || j.stage == "audio") && j.speed.isNotEmpty()) {
                j.message.substringAfterLast(" · ", "").takeIf { it.isNotEmpty() && it.first().isDigit() }?.let { parts += it }
                parts += j.speed
                if (j.eta.isNotEmpty()) parts += eta(j.eta)
            } else {
                parts += j.message.ifEmpty { stageName(j.stage) }.removeSuffix("…").replaceFirstChar { it.uppercase() }
            }
        }
    }
    return parts.distinct().joinToString(" · ")
}

/** Название карточки: пока его нет — короткая ссылка вместо полной. */
private fun cardTitle(j: JobInfo): String {
    val t = j.title.ifEmpty { j.url }
    if (!t.startsWith("http")) return t
    return t.substringAfter("://").removePrefix("www.").removePrefix("m.").let { if (it.length > 48) it.take(47) + "…" else it }
}

/** Одна попытка источника в каскаде: «soulseek — не нашёлся», «trackers — OK». */
data class Attempt(val source: String, val status: String, val reason: String)

/** Цепочка попыток трека (музыка) из cascade_json: [{source, status, reason}]. */
fun cascadeOf(j: JobInfo): List<Attempt> = try {
    val arr = JSONArray(j.cascadeJson)
    (0 until arr.length()).mapNotNull { i ->
        val o = arr.optJSONObject(i) ?: return@mapNotNull null
        Attempt(o.optString("source"), o.optString("status"), o.optString("reason"))
    }
} catch (_: Exception) {
    emptyList()
}

/** Низ-лист с цепочкой попыток источников: что пробовали и почему перешли дальше. */
@Composable
private fun CascadeSheet(chain: List<Attempt>, onDismiss: () -> Unit) {
    val c = MaterialTheme.colorScheme
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
    ) {
        Text(
            T("Попытки источников", "Source attempts"),
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 12.dp),
        )
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 32.dp)) {
            chain.forEachIndexed { i, a ->
                if (i > 0) Spacer(Modifier.height(10.dp))
                val (mark, color) = when (a.status) {
                    "ok" -> "OK" to c.tertiary
                    "failed" -> T("не вышло", "Failed") to c.error
                    else -> T("пропущен", "Skipped") to c.onSurfaceVariant
                }
                Column {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            a.source,
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Spacer(Modifier.width(10.dp))
                        Text(mark, style = MaterialTheme.typography.labelLarge, color = color)
                    }
                    if (a.reason.isNotEmpty()) {
                        Text(
                            a.reason,
                            style = MaterialTheme.typography.bodySmall,
                            color = c.onSurfaceVariant,
                            modifier = Modifier.padding(top = 2.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun JobCard(j: JobInfo, actions: QueueActions, lifted: Boolean, onRemove: () -> Unit, onMissing: () -> Unit = {}) {
    val st = LocalVgdStyle.current
    val c = MaterialTheme.colorScheme
    val ctx = LocalContext.current
    val pf = platformOf(j.url, j.audioOnly)
    val square = pf.music || j.audioOnly
    var menu by remember { mutableStateOf(false) }
    // Цепочка попыток источников (музыка): щелчок по строке статуса — лист снизу.
    val chain = remember(j.id, j.cascadeJson) { cascadeOf(j) }
    var chainOpen by remember { mutableStateOf(false) }
    // Готовая карточка: нажатие — открыть файл (у плейлиста — папку), «⋮» → «Перейти к папке».
    val openMain: (() -> Unit)? = if (j.state == JobState.DONE && j.files.isNotEmpty()) {
        {
            val ok = if (j.files.count { val m = Files.mime(java.io.File(it)); m.startsWith("video/") || m.startsWith("audio/") } > 1) {
                Files.folder(j.files)?.let { Files.openFolder(ctx, it) } ?: false
            } else {
                Files.main(j.files)?.let { Files.openFile(ctx, it) } ?: false
            }
            if (!ok) onMissing()
        }
    } else null
    KitCard(
        Modifier.fillMaxWidth().padding(horizontal = cardPad()).then(if (lifted) Modifier.shadow(12.dp, RoundedCornerShape(st.groupRadius)) else Modifier),
        onClick = openMain,
    ) {
        Row(Modifier.padding(start = 12.dp, top = 12.dp, bottom = 12.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Thumb(thumbFor(j.url, j.thumb), pf, if (square) 64.dp else 112.dp, 64.dp, st.thumbRadius)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    cardTitle(j),
                    style = if (st.kind == Kind.YOU) MaterialTheme.typography.titleSmall else MaterialTheme.typography.titleMedium.copy(fontSize = MaterialTheme.typography.bodyLarge.fontSize * 0.94f),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    statusLine(j),
                    style = MaterialTheme.typography.bodySmall,
                    color = c.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.then(
                        if (chain.isEmpty()) Modifier
                        else Modifier.clickable { chainOpen = true },
                    ),
                )
                if (j.state == JobState.RUNNING) {
                    Spacer(Modifier.height(8.dp))
                    KitProgress(if (j.percent > 0f) j.percent / 100f else null)
                }
                if (j.error.isNotEmpty()) {
                    Text(j.error, style = MaterialTheme.typography.bodySmall, color = c.error, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
                }
                if (j.notice.isNotEmpty()) {
                    Text(j.notice, style = MaterialTheme.typography.bodySmall, color = c.primary, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
                }
            }
            val tint = if (st.kind == Kind.IOS || st.kind == Kind.HARMONY) c.primary else c.onSurfaceVariant
            when (j.state) {
                JobState.QUEUED, JobState.RUNNING -> IconButton(onClick = { actions.pause(j.id) }) { Icon(Icons.Rounded.Pause, T("Пауза", "Paused"), tint = tint) }
                JobState.PAUSED -> IconButton(enabled = j.stage != "wait", onClick = { actions.resume(j.id) }) { Icon(Icons.Rounded.PlayArrow, T("Продолжить", "Resume"), tint = tint) }
                JobState.ERROR, JobState.CANCELLED -> IconButton(onClick = { actions.retry(j.id) }) { Icon(Icons.Rounded.Refresh, T("Повторить", "Retry"), tint = tint) }
                JobState.DONE -> Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                    Icon(Icons.Rounded.CheckCircle, T("Готово", "Done"), tint = c.tertiary)
                }
            }
            Box {
                IconButton(onClick = { menu = true }) {
                    Icon(if (st.kind == Kind.IOS) Icons.Rounded.MoreHoriz else Icons.Rounded.MoreVert, T("Ещё", "More"), tint = c.onSurfaceVariant)
                }
                DropdownMenu(menu, { menu = false }, shape = RoundedCornerShape(if (st.kind == Kind.YOU) 16.dp else 14.dp)) {
                    when (j.state) {
                        JobState.QUEUED, JobState.RUNNING -> DropdownMenuItem({ Text(T("Пауза", "Paused")) }, { menu = false; actions.pause(j.id) }, leadingIcon = { Icon(Icons.Rounded.Pause, null) })
                        JobState.PAUSED -> if (j.stage != "wait") DropdownMenuItem({ Text(T("Продолжить", "Resume")) }, { menu = false; actions.resume(j.id) }, leadingIcon = { Icon(Icons.Rounded.PlayArrow, null) })
                        else -> DropdownMenuItem({ Text(T("Скачать ещё раз", "Re-download")) }, { menu = false; actions.retry(j.id) }, leadingIcon = { Icon(Icons.Rounded.Refresh, null) })
                    }
                    if (j.state == JobState.DONE && j.files.isNotEmpty()) {
                        DropdownMenuItem({ Text(T("Открыть", "Open")) }, {
                            menu = false
                            if (Files.main(j.files)?.let { Files.openFile(ctx, it) } != true) onMissing()
                        }, leadingIcon = { Icon(Icons.Rounded.PlayArrow, null) })
                        DropdownMenuItem({ Text(T("Перейти к папке", "Open folder")) }, {
                            menu = false
                            if (Files.folder(j.files)?.let { Files.openFolder(ctx, it) } != true) onMissing()
                        }, leadingIcon = { Icon(Icons.Rounded.FolderOpen, null) })
                    }
                    DropdownMenuItem({ Text(T("Копировать ссылку", "Copy link")) }, {
                        menu = false
                        (ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText(T("ссылка", "Link"), j.url))
                    }, leadingIcon = { Icon(Icons.Rounded.Share, null) })
                    DropdownMenuItem(
                        { Text(if (j.isActive()) T("Отменить и убрать", "Cancel and remove") else T("Убрать", "Remove"), color = c.error) },
                        { menu = false; onRemove() },
                        leadingIcon = { Icon(Icons.Rounded.Delete, null, tint = c.error) },
                    )
                }
            }
        }
    }
    if (chainOpen && chain.isNotEmpty()) {
        CascadeSheet(chain, onDismiss = { chainOpen = false })
    }
}

/** Плашка «Доступна версия X»: обновить / позже / пропустить; прогресс скачивания; ошибка. */
@Composable
fun UpdateBanner(st: Updater.State) {
    val ctx = LocalContext.current
    val c = MaterialTheme.colorScheme
    // окно-вопрос «Дождаться Wi-Fi?»: версию попросили скачать в лимитной сети при экономии трафика
    val meteredAsk by Updater.meteredAsk.collectAsState()
    meteredAsk?.let { ask ->
        val mb = "%.1f".format(ask.size.toLong() / 1_048_576.0)
        AlertDialog(
            onDismissRequest = { Updater.dismissMeteredPrompt() },
            title = { Text(T("Доступна версия ${ask.version} (${mb} МБ)", "Version ${ask.version} available (${mb} MB)")) },
            text = {
                Text(T("Сеть лимитная. Чтобы сэкономить трафик, подключитесь к Wi-Fi и снова запустите скачивание вручную.", "This network is metered. To save data, connect to Wi-Fi and start the download again manually."))
            },
            confirmButton = { KitButton(T("Не сейчас", "Not now"), { Updater.dismissMeteredPrompt() }, kind = Btn.PRIMARY) },
            dismissButton = { KitButton(T("Скачать сейчас ($mb МБ)", "Download now ($mb MB)"), { Updater.downloadNow(ctx, ask) }, kind = Btn.TEXT) },
        )
    }
    val info = when (st) {
        is Updater.State.Found -> st.info
        is Updater.State.Downloading -> st.info
        is Updater.State.Installing -> st.info
        is Updater.State.NeedPermission -> st.info
        is Updater.State.Error -> st.info
        else -> null
    }
    KitCard(Modifier.fillMaxWidth().padding(horizontal = cardPad()), color = c.primaryContainer) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.SystemUpdate, null, tint = c.onPrimaryContainer)
                Spacer(Modifier.width(12.dp))
                Text(
                    when (st) {
                        is Updater.State.Error -> st.message
                        is Updater.State.Installing -> T("Ставлю версию ${info?.version}…", "Installing version ${info?.version}…")
                        is Updater.State.NeedPermission -> T("Разрешите установку обновлений в открывшейся настройке и вернитесь", "Allow update installation in the settings that opened and come back")
                        else -> T("Доступна версия ${info?.version}", "Version ${info?.version} available")
                    },
                    style = MaterialTheme.typography.titleSmall,
                    color = if (st is Updater.State.Error) c.error else c.onPrimaryContainer,
                    modifier = Modifier.weight(1f),
                )
            }
            if (st is Updater.State.Found && info != null && info.notes.isNotBlank()) {
                Text(
                    info.notes.lines().map { it.trim().removePrefix("#").removePrefix("#").removePrefix("-").removePrefix("*").trim() }
                        .filter { it.isNotEmpty() }.take(4).joinToString("\n") { "• $it" },
                    style = MaterialTheme.typography.bodySmall,
                    color = c.onPrimaryContainer,
                    maxLines = 5,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (st is Updater.State.Downloading) {
                KitProgress(if (st.total > 0) st.done.toFloat() / st.total else null)
                Text(
                    T("${st.done / 1_048_576} из ${st.total / 1_048_576} МБ", "${st.done / 1_048_576} of ${st.total / 1_048_576} MB"),
                    style = MaterialTheme.typography.bodySmall,
                    color = c.onPrimaryContainer,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                when (st) {
                    is Updater.State.Found -> {
                        KitButton(T("Обновить", "Update"), { Updater.download(ctx, st.info) }, icon = Icons.Rounded.Download)
                        KitButton(T("Позже", "Later"), { Updater.dismiss() }, kind = Btn.TEXT)
                        KitButton(T("Пропустить", "Skip"), {
                            io.github.vivegass.vgd.core.updateSkip(st.info.version)
                            Updater.dismiss()
                        }, kind = Btn.TEXT)
                    }
                    is Updater.State.NeedPermission -> KitButton(T("Открыть настройку", "Open settings"), { Updater.install(ctx, st.info, st.file) })
                    is Updater.State.Error -> {
                        if (info != null) KitButton(T("Ещё раз", "Retry"), { Updater.download(ctx, info) }, kind = Btn.TONAL)
                        KitButton(T("Закрыть", "Close"), { Updater.dismiss() }, kind = Btn.TEXT)
                    }
                    else -> {}
                }
            }
        }
    }
}

/**
 * Как сделать «Поделиться» в одно нажатие. Свой ряд приложений в панели YouTube составляет сам YouTube
 * (туда сторонние приложения не попадают); в системной панели («Ещё») приложение можно закрепить сверху.
 */
@Composable
private fun ShareHintDialog(onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Icons.Rounded.IosShare, null) },
        title = { Text(T("Скачивать прямо из YouTube", "Download right from YouTube")) },
        text = {
            Text(
                T("1. В YouTube: «Поделиться» → «Ещё».\n", "1. In YouTube: «Share» → «More».\n") +
                    T("2. Выберите «VGD: скачать» (или «VGD: звук» — только звук).\n", "2. Choose «VGD: Download» (or «VGD: Audio» — audio only).\n") +
                    T("3. Чтобы приложение всегда было сверху: в той же панели долго нажмите «VGD: скачать» → «Закрепить».\n\n", "3. To keep the app on top: long-press «VGD: Download» in that panel → «Pin».\n\n") +
                    T("В короткий ряд самого YouTube (Telegram, Discord…) сторонние приложения не попадают — его составляет YouTube.", "Third-party apps can't appear in YouTube's own short row (Telegram, Discord…) — YouTube controls it."),
            )
        },
        confirmButton = { KitButton(T("Понятно", "Got it"), onDismiss, kind = Btn.TEXT) },
    )
}

// ---------- «Журнал» ----------

@Composable
private fun LogScreen(nav: @Composable () -> Unit) {
    val log by Vgd.log.collectAsState()
    LogContent(log, nav)
}

@Composable
fun LogContent(log: List<String>, nav: @Composable () -> Unit) {
    val ctx = LocalContext.current
    var find by rememberSaveable { mutableStateOf("") }
    val shown = remember(log, find) { if (find.isBlank()) log else log.filter { it.contains(find, ignoreCase = true) } }
    val state = rememberLazyListState()
    LaunchedEffect(shown.size) { if (shown.isNotEmpty()) state.scrollToItem(shown.size) }
    val c = MaterialTheme.colorScheme
    VgdScaffold(
        title = T("Журнал", "Log"),
        bottomBar = nav,
        actions = {
            // отправить журнал (например, в Telegram — разобраться, что не скачалось)
            IconButton(onClick = {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, shown.takeLast(500).joinToString("\n"))
                ctx.startActivity(Intent.createChooser(send, T("Журнал Very Good Downloader", "Very Good Downloader log")))
            }) { Icon(Icons.Rounded.Share, contentDescription = T("Отправить журнал", "Share log")) }
        },
    ) { inner ->
        SelectionContainer {
            LazyColumn(
                state = state,
                contentPadding = PaddingValues(top = inner.calculateTopPadding() + 4.dp, bottom = inner.calculateBottomPadding() + 16.dp),
                modifier = Modifier.fillMaxSize(),
            ) {
                item(key = "find") {
                    KitTextField(
                        find, { find = it }, T("Поиск в журнале", "Search log"),
                        Modifier.padding(horizontal = cardPad()).padding(bottom = 8.dp),
                        singleLine = true,
                        trailing = { Icon(Icons.Rounded.Search, null) },
                    )
                }
                items(shown) { line ->
                    val color = when {
                        line.startsWith("Ошибка") || line.startsWith("Error") -> c.error
                        line.startsWith("Внимание") || line.startsWith("Предупреждение") || line.startsWith("Warning") -> c.primary
                        else -> c.onSurface
                    }
                    Text(
                        line,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        lineHeight = 16.sp,
                        color = color,
                        modifier = Modifier.padding(horizontal = cardPad() + 4.dp, vertical = 2.dp),
                    )
                }
            }
        }
    }
}

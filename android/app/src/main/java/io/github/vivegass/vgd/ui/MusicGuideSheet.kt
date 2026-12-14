@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.vivegass.vgd.ui

import io.github.vivegass.vgd.T
import io.github.vivegass.vgd.tg
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.LocalContext

// ---------- шпаргалка по источникам и качеству музыки ----------
// Тексты — зеркало десктопной шпаргалки (rust/desktop/src/bin/gui/music_guide.rs);
// статусы — из ReadinessInfo (UniFFI), null — «всё не настроено».

/** Плашка готовности на Главной: сколько источников готовы и ссылка на шпаргалку. */
@Composable
fun GuideBanner(readyCount: Int, totalCount: Int, onOpen: () -> Unit, onDismiss: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(c.secondaryContainer)
            .padding(start = 16.dp, end = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            T("Источники: готовы $readyCount из $totalCount · Как выжать максимум?", "Sources: $readyCount of $totalCount ready · How do I get the best quality?"),
            style = MaterialTheme.typography.bodySmall,
            color = c.onSecondaryContainer,
            maxLines = 1,
            modifier = Modifier
                .weight(1f)
                .clickable(onClick = onOpen)
                .padding(vertical = 10.dp),
        )
        IconButton(onClick = onDismiss) {
            Icon(
                Icons.Rounded.Close,
                contentDescription = T("Скрыть", "Hide"),
                tint = c.onSecondaryContainer,
                modifier = Modifier.size(18.dp),
            )
        }
    }
}

/** Чип `? Гид` рядом с полосой пресетов — когда плашка скрыта. */
@Composable
fun GuideChip(onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(50),
        color = c.secondaryContainer,
    ) {
        Text(
            T("? Гид", "? Guide"),
            style = MaterialTheme.typography.labelLarge,
            color = c.onSecondaryContainer,
            maxLines = 1,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
        )
    }
}

/** Бейдж статуса источника: галочки — tertiary, предупреждение — серый. */
@Composable
private fun GuideBadge(text: String, warn: Boolean = false) {
    val c = MaterialTheme.colorScheme
    val color = if (warn) c.onSurfaceVariant else c.tertiary
    Box(
        Modifier
            .clip(RoundedCornerShape(50))
            .background(color.copy(alpha = 0.14f))
            .padding(horizontal = 10.dp, vertical = 5.dp),
    ) {
        Text(text, style = MaterialTheme.typography.labelMedium, color = color, maxLines = 1)
    }
}

/** Тональная кнопка быстрого действия в строке источника. */
@Composable
private fun GuideAction(text: String, onClick: () -> Unit) {
    KitButton(text, onClick, kind = Btn.TONAL)
}

/** Строка источника шпаргалки: название и описание слева, статус справа. */
@Composable
private fun GuideRow(title: String, subtitle: String, divider: Boolean = true, trailing: @Composable () -> Unit) {
    KitRow(title, subtitle, divider = divider, trailing = trailing)
}

/** Карточка-раздел шпаргалки: заголовок над карточкой и строки источников. */
@Composable
private fun GuideCard(title: String, rows: @Composable () -> Unit) {
    Column(Modifier.padding(bottom = 12.dp)) {
        SectionHeader(title)
        KitCard(Modifier.fillMaxWidth()) { rows() }
    }
}

/**
 * Шпаргалка по источникам и качеству: QR-перенос с ПК, база на каждый день,
 * охота за FLAC/Hi-Res и необязательные торрент-индексаторы.
 */
@Composable
fun MusicGuideSheet(
    readiness: io.github.vivegass.vgd.core.ReadinessInfo?,
    torznabConfigured: Boolean = false,
    onDismiss: () -> Unit,
    onVkLogin: () -> Unit,
    onYandexLogin: () -> Unit,
    onSoulseek: () -> Unit,
    onKhinsider: () -> Unit,
    onBandcampZvuk: () -> Unit,
    onTorznab: () -> Unit,
    onScanQr: () -> Unit,
    onTelegramSaved: (org.json.JSONObject) -> Unit = {},
) {
    val st = LocalVgdStyle.current
    val c = MaterialTheme.colorScheme
    val context = LocalContext.current
    var telegramOpen by remember { mutableStateOf(false) }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = if (st.kind == Kind.YOU) c.surfaceContainerLow else pageColor(),
        shape = RoundedCornerShape(topStart = if (st.kind == Kind.IOS) 14.dp else 28.dp, topEnd = if (st.kind == Kind.IOS) 14.dp else 28.dp),
    ) {
        LazyColumn(contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 32.dp)) {
            item {
                Text(
                    T("Шпаргалка по источникам и качеству", "Guide to sources and quality"),
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp),
                )
            }
            // QR-перенос входов с пк
            item {
                KitCard(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
                    KitRow(
                        T("Перенос с компьютера", "Import from PC"),
                        T("Перенесите поддерживаемые входы с ПК по QR-коду.", "Import supported sign-ins from your PC with a QR code.") + " " + tg(context, "telegram_lan_note"),
                        icon = Icons.Rounded.QrCodeScanner,
                        tint = Tint.BLUE,
                        trailing = {
                            if (readiness?.lanPaired == true) {
                                GuideBadge(T("✓ Синхронизировано с ПК", "✓ Synced"))
                            } else {
                                GuideAction(T("Сканировать QR с ПК", "Scan QR"), onScanQr)
                            }
                        },
                    )
                }
            }
            item {
                GuideCard(T("База на каждый день — Средний / Высокий", "Everyday picks — Medium / High")) {
                    // ВК: вход есть, но источник может быть выключен галочкой
                    GuideRow(T("ВК", "VK"), T("~70% любых треков и русской сцены за 8 сек", "~70% of tracks including Russian releases in 8 sec")) {
                        when {
                            readiness?.vk == true -> GuideBadge(T("✓ Активен", "✓ Active"))
                            readiness?.vkLoggedIn == true -> GuideBadge(T("Выключено", "Off"), warn = true)
                            else -> GuideAction(T("Войти", "Sign in"), onVkLogin)
                        }
                    }
                    GuideRow(T("Яндекс Музыка", "Yandex Music"), T("официальный CD-FLAC с Плюсом за 5–8 сек", "Official CD-quality FLAC with Plus in 5–8 sec")) {
                        when {
                            readiness?.yandex == true -> GuideBadge(T("✓ Активен", "✓ Active"))
                            readiness?.yandexLoggedIn == true -> GuideBadge(T("Выключено", "Off"), warn = true)
                            else -> GuideAction(T("Войти", "Sign in"), onYandexLogin)
                        }
                    }
                    // Готовность означает только наличие конфигурации, не доступность конкретного релиза.
                    GuideRow("NetEase", T("Участвует только в lossless-форматах. Задайте cookie или собственный пул шлюзов в VGD_NETEASE_GATEWAYS; пул применяется после перезапуска.", "Participates only in lossless formats. Set a cookie or your own gateway pool with VGD_NETEASE_GATEWAYS; the pool takes effect after restarting.")) {
                        if (readiness?.netease == true) {
                            GuideBadge(T("✓ Настроен", "✓ Configured"))
                        } else {
                            GuideBadge(T("Нужна настройка", "Needs setup"), warn = true)
                        }
                    }
                    // Hitmoz — русские и поп-треки mp3 за секунды, без входа; в lossless-проходах пропускается
                    GuideRow("Hitmoz (MP3)", T("в «среднем» качает русские и поп-треки за секунды из коробки, даже без аккаунтов — только lossy", "On «Medium» it grabs Russian and pop tracks in seconds out of the box, no account needed — lossy only"), divider = false) { GuideBadge(T("✓ Из коробки", "✓ Ready")) }
                }
            }
            item {
                GuideCard(T("Охота за FLAC, Hi-Res 24-bit и редкостями", "Find FLAC, 24-bit Hi-Res and rarities")) {
                    GuideRow(tg(context, "telegram_settings_title"), tg(context, "telegram_settings_description")) {
                        if (readiness?.telegram == true) GuideBadge(T("✓ Готово", "✓ Ready"))
                        else GuideAction(T("Настроить", "Set up")) { telegramOpen = true }
                    }
                    GuideRow("Soulseek", T("главная P2P-сеть аудиофилов 24/192; впиши любой придуманный логин/пароль", "The go-to P2P network for 24/192 audio; pick any username/password")) {
                        if (readiness?.soulseek == true) {
                            GuideBadge(T("✓ Настроен", "✓ Set up"))
                        } else {
                            GuideAction(T("Ввести логин", "Enter login"), onSoulseek)
                        }
                    }
                    GuideRow("KHInsider", T("крупнейший архив игровых OST во FLAC; один клик по галочке Cloudflare", "The largest archive of game OSTs in FLAC; complete the Cloudflare check once")) {
                        when {
                            readiness?.khinsider == true -> GuideBadge(T("✓ Активен", "✓ Active"))
                            readiness?.khinsiderState == "expired" -> GuideAction(T("Нужно обновить", "Update needed"), onKhinsider)
                            else -> GuideAction(T("Пройти проверку", "Verify"), onKhinsider)
                        }
                    }
                    GuideRow(T("Bandcamp и Звук", "Bandcamp & Zvuk"), T("$0 релизы Bandcamp и Internet Archive работают сами; вход для покупок Bandcamp или токена СберПрайма", "$0 releases on Bandcamp and Internet Archive work out of the box; sign in for Bandcamp purchases or a SberPrime token"), divider = false) {
                        if (readiness?.let { it.bandcamp && it.zvukConfigured } == true) {
                            GuideBadge(T("✓ Готово", "✓ Ready"))
                        } else {
                            GuideAction(T("Настроить", "Set up"), onBandcampZvuk)
                        }
                    }
                }
            }
            item {
                GuideCard(T("Торрент-индексаторы — необязательно", "Torrent indexers — optional")) {
                    GuideRow(T("Трекеры", "Trackers"), T("открытые трекеры уже встроены", "Public trackers are built in")) { GuideBadge(T("✓ Активны", "✓ Active")) }
                    GuideRow("Torznab", T("Prowlarr/Jackett на своём сервере — только если уже есть; обычному пользователю не нужно", "Self-hosted Prowlarr/Jackett — only if you already use it; most people don't need it"), divider = false) {
                        if (torznabConfigured) {
                            GuideBadge(T("✓ Настроен", "✓ Set up"))
                        } else {
                            GuideAction(T("Настроить", "Set up"), onTorznab)
                        }
                    }
                }
            }
        }
    }
    if (telegramOpen) TelegramSettingsSheet(onDismiss = { telegramOpen = false }, onSaved = onTelegramSaved)
}

@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.vivegass.vgd.ui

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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp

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
            "Источники: готовы $readyCount из $totalCount · Как выжать максимум?",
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
                contentDescription = "Скрыть",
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
            "? Гид",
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
) {
    val st = LocalVgdStyle.current
    val c = MaterialTheme.colorScheme
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = if (st.kind == Kind.YOU) c.surfaceContainerLow else pageColor(),
        shape = RoundedCornerShape(topStart = if (st.kind == Kind.IOS) 14.dp else 28.dp, topEnd = if (st.kind == Kind.IOS) 14.dp else 28.dp),
    ) {
        LazyColumn(contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 32.dp)) {
            item {
                Text(
                    "Шпаргалка по источникам и качеству",
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp),
                )
            }
            // QR-перенос входов с пк
            item {
                KitCard(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
                    KitRow(
                        "Перенос с компьютера",
                        "Уже настроил аккаунты на компьютере? Перенеси все входы в 1 тап по QR-коду!",
                        icon = Icons.Rounded.QrCodeScanner,
                        tint = Tint.BLUE,
                        trailing = {
                            if (readiness?.lanPaired == true) {
                                GuideBadge("✓ Синхронизировано с ПК")
                            } else {
                                GuideAction("Сканировать QR с ПК", onScanQr)
                            }
                        },
                    )
                }
            }
            item {
                GuideCard("База на каждый день — Средний / Высокий") {
                    // ВК: вход есть, но источник может быть выключен галочкой
                    GuideRow("ВК", "~70% любых треков и русской сцены за 8 сек") {
                        when {
                            readiness?.vk == true -> GuideBadge("✓ Активен")
                            readiness?.vkLoggedIn == true -> GuideBadge("Выключено", warn = true)
                            else -> GuideAction("Войти", onVkLogin)
                        }
                    }
                    GuideRow("Яндекс Музыка", "официальный CD-FLAC с Плюсом за 5–8 сек") {
                        when {
                            readiness?.yandex == true -> GuideBadge("✓ Активен")
                            readiness?.yandexLoggedIn == true -> GuideBadge("Выключено", warn = true)
                            else -> GuideAction("Войти", onYandexLogin)
                        }
                    }
                    // NetEase — пул публичных шлюзов: бесплатно и без входа
                    GuideRow("NetEase", "бесплатный мировой и азиатский FLAC") { GuideBadge("✓ Из коробки") }
                    // Hitmoz — русские и поп-треки mp3 за секунды, без входа; в lossless-проходах пропускается
                    GuideRow("Hitmoz (MP3)", "в «среднем» качает русские и поп-треки за секунды из коробки, даже без аккаунтов — только lossy", divider = false) { GuideBadge("✓ Из коробки") }
                }
            }
            item {
                GuideCard("Охота за FLAC, Hi-Res 24-bit и редкостями") {
                    GuideRow("Soulseek", "главная P2P-сеть аудиофилов 24/192; впиши любой придуманный логин/пароль") {
                        if (readiness?.soulseek == true) {
                            GuideBadge("✓ Настроен")
                        } else {
                            GuideAction("Ввести логин", onSoulseek)
                        }
                    }
                    GuideRow("KHInsider", "крупнейший архив игровых OST во FLAC; один клик по галочке Cloudflare") {
                        when {
                            readiness?.khinsider == true -> GuideBadge("✓ Активен")
                            readiness?.khinsiderState == "expired" -> GuideAction("Нужно обновить", onKhinsider)
                            else -> GuideAction("Пройти проверку", onKhinsider)
                        }
                    }
                    GuideRow("Bandcamp и Звук", "$0 релизы Bandcamp и Internet Archive работают сами; вход для покупок Bandcamp или токена СберПрайма", divider = false) {
                        if (readiness?.let { it.bandcamp && it.zvukConfigured } == true) {
                            GuideBadge("✓ Готово")
                        } else {
                            GuideAction("Настроить", onBandcampZvuk)
                        }
                    }
                }
            }
            item {
                GuideCard("Торрент-индексаторы — необязательно") {
                    GuideRow("Трекеры", "открытые трекеры уже встроены") { GuideBadge("✓ Активны") }
                    GuideRow("Torznab", "Prowlarr/Jackett на своём сервере — только если уже есть; обычному пользователю не нужно", divider = false) {
                        if (torznabConfigured) {
                            GuideBadge("✓ Настроен")
                        } else {
                            GuideAction("Настроить", onTorznab)
                        }
                    }
                }
            }
        }
    }
}

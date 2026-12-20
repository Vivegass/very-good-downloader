package io.github.vivegass.vgd

import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.os.LocaleList
import io.github.vivegass.vgd.core.saveSettingsJson
import io.github.vivegass.vgd.core.settingsJson
import org.json.JSONObject
import java.util.Locale

/**
 * Язык интерфейса: `Системный | Русский | English`.
 *
 * Выбор хранится в том же `settings.json`, что и на ПК (`language`), поэтому приходит
 * и уходит по LAN-синхронизации настроек. Переключение мгновенное: строка меняется в
 * Compose без перезапуска, а активные загрузки в `DownloadService` не трогаются.
 */
object I18n {
    /** Выбор пользователя: "system" | "ru" | "en". */
    @Volatile private var choice: String = "system"

    /** Фактический язык: "ru" | "en". */
    @Volatile var lang: String = systemLang()
        private set

    fun systemLang(): String =
        if (Locale.getDefault().language.lowercase().startsWith("ru")) "ru" else "en"

    fun choice(): String = choice

    /** Прочитать выбор из settings.json (при старте приложения). */
    fun load(context: Context) {
        choice = runCatching {
            JSONObject(settingsJson()).optString("language", "system")
        }.getOrDefault("system")
        apply(context, choice)
    }

    /** Сохранить выбор и применить его сразу. */
    fun set(context: Context, value: String) {
        try {
            val o = JSONObject(settingsJson())
            o.put("language", value)
            saveSettingsJson(o.toString())
        } catch (e: Exception) {
            Vgd.addLog(T("Ошибка: настройки: ", "Error: settings: ") + e.text())
            return
        }
        choice = value
        apply(context, value)
    }

    /** Только для тестов: зафиксировать язык без записи в настройки и без ядра. */
    fun forceLang(value: String) {
        lang = if (value == "ru") "ru" else "en"
    }

    private fun apply(context: Context, value: String) {
        lang = when (value) {
            "ru" -> "ru"
            "en" -> "en"
            else -> systemLang()
        }
        // Ядро: язык ОС телефона + выбор пользователя (атомарный резолвер в vgd-core).
        runCatching { io.github.vivegass.vgd.core.setSystemLocale(Locale.getDefault().language) }
        runCatching { io.github.vivegass.vgd.core.setLanguage(value) }
        // Системная локаль приложения: переживает пересоздание Activity, служба загрузок не останавливается.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching {
                val lm = context.getSystemService(Context.LOCALE_SERVICE) as android.app.LocaleManager
                lm.applicationLocales = when (value) {
                    "ru" -> LocaleList.forLanguageTags("ru")
                    "en" -> LocaleList.forLanguageTags("en")
                    else -> LocaleList.getEmptyLocaleList()
                }
            }
        }
    }
}

/** Пара «русский, английский» для Compose и обычных строк: `T("Готово", "Done")`. */
fun T(ru: String, en: String): String = if (I18n.lang == "ru") ru else en

/**
 * Разрешение `telegram_*` строки через приложенный контекст.
 * На Android до 13 тоже используем выбранный язык приложения.
 */
fun tg(context: Context, key: String): String {
    val config = Configuration(context.resources.configuration)
    val locale = Locale.forLanguageTag(I18n.lang)
    val localized = if (config.locales[0]?.language == locale.language) context else {
        config.setLocale(locale)
        context.createConfigurationContext(config)
    }
    val resId = localized.resources.getIdentifier(key, "string", context.packageName)
    return if (resId == 0) key else localized.getString(resId)
}

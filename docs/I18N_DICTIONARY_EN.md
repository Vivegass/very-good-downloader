# Very Good Downloader — US English localization dictionary

Все **2 355 ключей** из `I18N_RU_INVENTORY.md` в исходном порядке. В **RU** оставлен оригинал. В **Файл/Контекст** сохранены местоположение, ограничение и контекст из реестра.

В **EN** сохранены форматные плейсхолдеры, пути, имена файлов и технические литералы. Значения, помеченные в оригинале как непереводимые, оставлены без изменений. Русские фрагменты внутри существующих путей, регулярных выражений и выражений `${…}` сохранены намеренно.

При интеграции обновляйте распознаваемые маркеры и соответствующие сообщения вместе. Это относится к `watch.match.*`, `core.pool.*`, `bench.16–21`, `network:` и префиксам окраски журнала. Строки ядра остаются строчными и на Android, поэтому проверка префиксов Android должна учитывать оба регистра. У `ext.site.yandex.head_btn_title` сохранено исходное выражение `${…}` целиком. Английский текст ветки исполнителя находится в `ext.site.yandex.head_btn_title_artist`.

## 1. Desktop main screen (vgd-gui.rs)

### Навигация (боковая панель / полоса сверху-снизу)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.nav.settings | настройки | settings | vgd-gui.rs:1943 — пункт навигации (подпись); vgd-gui.rs:3661 — список подписей для расчёта ширины панели<br>lowercase, коротко<br>Переход на страницу настроек; заголовок самой страницы рисует gui/settings_ui.rs. |
| main.nav.subs | подписки | subscriptions | vgd-gui.rs:1944 — пункт навигации; vgd-gui.rs:2752 — заголовок страницы (PageHeader); vgd-gui.rs:3661 — расчёт ширины<br>lowercase, коротко<br>Страница подписок: каналы/плейлисты, которые проверяются на новинки. |
| main.nav.log | журнал | log | vgd-gui.rs:1945 — пункт навигации; vgd-gui.rs:3003 — заголовок страницы (PageHeader); vgd-gui.rs:3661 — расчёт ширины<br>lowercase, коротко<br>Страница журнала событий и ошибок. |

### Пиллы режимов (переключатель «видео / музыка»)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.pill.video | видео | video | vgd-gui.rs:3893 — сегмент переключателя режима (MODE_OPTIONS); vgd-gui.rs:406 — stage_name("video") → статус карточки загрузки<br>lowercase, ≤1–2 коротких слова<br>Левый сегмент свитчера режима у поля ввода; тем же словом подписывается этап скачивания видео в карточке. |
| main.pill.music | музыка | music | vgd-gui.rs:3893 — сегмент переключателя режима (MODE_OPTIONS)<br>lowercase, ≤1–2 коротких слова<br>Правый сегмент: режим каскада музыкальных источников с пресетами. |
| main.mode.tip.video | видео и плейлисты: качество до 4k | video and playlists: up to 4k | vgd-gui.rs:3948 — тултип сегмента «видео»<br>lowercase, без ограничений<br>Подсказка при наведении на сегмент режима видео. |
| main.mode.tip.music | музыка: пресеты качества и каскад источников | music: quality presets and source priority | vgd-gui.rs:3949 — тултип сегмента «музыка»<br>lowercase, без ограничений<br>Подсказка при наведении на сегмент режима музыки. |

### Пресеты (сегменты качества)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.preset.high | высокий | high | vgd-gui.rs:2116, 2188 — сегмент пресета музыки; vgd-gui.rs:2574 — сводка music_summary под полем<br>lowercase, ≤1–2 коротких слова<br>Пресет «честный FLAC с фоллбэком»; подпись также входит в строку-сводку «музыка · пресет …». |
| main.preset.high.tip | честный CD/Studio FLAC с быстрым фоллбэком | genuine cd/studio flac with a quick fallback | vgd-gui.rs:2189 — тултип сегмента «высокий»<br>lowercase, без ограничений<br>Пояснение пресета при наведении. |
| main.preset.medium | средний | medium | vgd-gui.rs:2116, 2193 — сегмент пресета музыки; vgd-gui.rs:2575 — сводка<br>lowercase, ≤1–2 коротких слова<br>Быстрый lossy-пресет. |
| main.preset.medium.tip | быстрый MP3/AAC/Opus за ~5 сек | fast mp3/aac/opus in ~5 sec | vgd-gui.rs:2194 — тултип сегмента «средний»<br>lowercase, без ограничений<br>Пояснение пресета при наведении. |
| main.preset.hires.tip | турнир всех FLAC-источников на 24-bit/96–192 кГц без lossy | flac source shootout for 24-bit/96–192 khz with no lossy fallback | vgd-gui.rs:2199 — тултип сегмента «hi-res»<br>lowercase, без ограничений<br>Пояснение hi-res пресета; сама подпись «hi-res» — латиница, в таблицу не включена. |
| main.preset.custom | свой | custom | vgd-gui.rs:2119, 2207 — сегмент пресета музыки (появляется при своих источниках); vgd-gui.rs:2577 — сводка<br>lowercase, ≤1–2 коротких слова<br>Пресет со своим порядком источников. |
| main.preset.custom.tip | свой порядок источников из «настройки → музыка и источники» | custom source order from «settings → music» | vgd-gui.rs:2208 — тултип сегмента «свой»<br>lowercase, без ограничений<br>Подсказка, где настраивается свой порядок. |
| main.height.max | макс | max | vgd-gui.rs:400 — height_short (значение по умолчанию); vgd-gui.rs:4371 — сегмент «макс. fps» в редакторе параметров<br>lowercase, 1 слово<br>Вариант «без ограничения» для качества видео и лимита fps. |

### Поле ввода и верхняя панель

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.input.placeholder.music | вставь ссылку, плейлист или название трека | paste a link, a playlist or a track name | vgd-gui.rs:2070 — плейсхолдер Omnibox (режим музыки)<br>lowercase, без ограничений<br>Подсказка в поле, пока режим «музыка»: принимаются ссылки, плейлисты и текстовый поиск. |
| main.input.placeholder.video | вставь ссылку на видео или плейлист | paste a video or playlist link | vgd-gui.rs:2072 — плейсхолдер Omnibox (режим видео)<br>lowercase, без ограничений<br>Подсказка в поле, пока режим «видео». |
| main.btn.download | скачать | download | vgd-gui.rs:1942 — пункт навигации; vgd-gui.rs:2109 — расчёт ширины; vgd-gui.rs:2236 — главная кнопка-пилюля под полем; vgd-gui.rs:1230 — тултип строки каталога; vgd-gui.rs:1432 — кнопка в окне дискографии; vgd-gui.rs:2320 — пилюля в плашке «скопирована ссылка»; vgd-gui.rs:3661 — расчёт ширины навигации<br>lowercase, коротко<br>Основное действие «поставить в очередь» (Ctrl+Enter); одна и та же строка в навигации, на кнопке и в диалогах. |
| main.btn.paste | вставить | paste | vgd-gui.rs:2110 — расчёт ширины; vgd-gui.rs:2240 — кнопка-пилюля справа<br>lowercase, коротко<br>Вставить из буфера обмена и сразу начать скачивание. |
| main.btn.paste.tip | вставить ссылку из буфера и сразу скачать | paste a link from the clipboard and download it right away | vgd-gui.rs:2245 — тултип кнопки «вставить»<br>lowercase, без ограничений<br>Пояснение кнопки вставки. |
| main.btn.folder.tip | открыть папку загрузок | open downloads folder | vgd-gui.rs:2251 — тултип кнопки-папки справа<br>lowercase, без ограничений<br>Открыть текущую папку загрузок в Проводнике. |
| main.chip.guide | ? гид | ? guide | vgd-gui.rs:2115 — расчёт ширины чипа; видимый чип рисует gui/music_guide.rs:102<br>lowercase, ≤1–2 коротких слова<br>Чип «? гид» слева от кнопки папки в режиме музыки (шпаргалка по источникам). |
| main.link.ext | ↓ кнопки скачивания прямо на сайтах — установить расширение для браузера | ↓ download buttons right on supported sites — install the browser extension | vgd-gui.rs:2301 — ссылка под полем<br>lowercase, без ограничений<br>Показывается, пока расширение браузера не установлено; ведёт на страницу настроек. |
| main.spotify.banner | spotify отдаёт программе только первые 100 треков плейлиста. если треков больше — откройте плейлист                              в браузере и нажмите там кнопку «скачать плейлист» (расширение very good downloader): она передаст весь список. | spotify only sends the first 100 tracks of a playlist to the app. for longer playlists — open the playlist                              in your browser and click «download playlist» (very good downloader extension): that sends the full list. | vgd-gui.rs:2292–2296 — жёлтая предупреждающая плашка<br>lowercase, без ограничений<br>Показывается, когда в поле ссылка Spotify (ограничение API). В исходнике между «плейлист» и «в браузере» — 30 пробелов. |
| main.clip.label | скопирована ссылка: | link copied: | vgd-gui.rs:2311 — подпись в плашке предложения<br>lowercase, коротко<br>Плашка «скачать скопированную ссылку?», когда программа заметила ссылку в буфере обмена. |
| main.clip.deny | не надо | dismiss | vgd-gui.rs:2317 — тултип крестика плашки предложения<br>lowercase, ≤1–2 коротких слова<br>Скрыть предложение скачать ссылку из буфера. |

### Папка загрузок (раскрытие «папка: … ▾»)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.link.folder | папка: {dir} ▾ | folder: {dir} ▾ | vgd-gui.rs:2447 — ссылка-раскрывашка под полем (когда «параметры» свернуты)<br>lowercase, коротко<br>Показывает текущую папку загрузок (сокращённую), раскрывает список недавних папок. |
| main.folders.current | сейчас | current | vgd-gui.rs:2490 — бейдж StatusBadge::ok у текущей папки<br>lowercase, 1 слово<br>Отметка активной папки в списке недавних. |
| main.folders.pick | выбрать | choose | vgd-gui.rs:2491 — пилюля у недавней папки<br>lowercase, ≤1–2 коротких слова<br>Сделать эту папку текущей. |
| main.folders.other | другая папка… | other folder… | vgd-gui.rs:2504 — пилюля внизу списка папок<br>lowercase, ≤1–2 коротких слова<br>Выбрать произвольную папку через диалог. |
| main.folders.open | открыть | open | vgd-gui.rs:2507 — пилюля внизу списка папок<br>lowercase, 1 слово<br>Открыть текущую папку в Проводнике. |

### Карточки параметров видео («параметры ▴/▾» на главной)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.opts.heading | параметры ▴ / параметры ▾ | options ▴ / options ▾ | vgd-gui.rs:2366 — заголовок-раскрывашка (format! со стрелкой ▴ развёрнуто / ▾ свёрнуто)<br>lowercase, 1 слово + стрелка<br>Раскрывает/сворачивает карточки параметров для следующих ссылок. |
| main.opts.tip.collapse | свернуть | collapse | vgd-gui.rs:2371 — тултип заголовка (развёрнутый вид)<br>lowercase, 1 слово<br>Подсказка на заголовке при открытых параметрах. |
| main.opts.tip.music | формат, тексты песен, микс → треки, папка и структура для следующих ссылок | format, lyrics, mix → tracks, folder and layout for the next links | vgd-gui.rs:2373 — тултип заголовка (режим музыки)<br>lowercase, без ограничений<br>Что внутри карточек параметров в режиме музыки. |
| main.opts.tip.video | фрагмент, только звук, микс → треки, качество и формат для следующих ссылок | clip, audio only, mix → tracks, quality and format for the next links | vgd-gui.rs:2375 — тултип заголовка (режим видео)<br>lowercase, без ограничений<br>Что внутри карточек параметров в режиме видео. |
| main.opts.summary | параметры: {list} | options: {list} | vgd-gui.rs:2361 — серая строка рядом с заголовком (список через «·»)<br>lowercase, без ограничений<br>Краткая сводка активных отклонений параметров от обычных. |
| main.opts.part.preset | пресет «{name}» | «{name}» preset | vgd-gui.rs:2341 — часть сводки «параметры: …»<br>lowercase, без ограничений<br>В сводку попадает выбранный для следующих ссылок пресет. |
| main.opts.part.custom | свои настройки | custom settings | vgd-gui.rs:2344 — часть сводки<br>lowercase, ≤1–2 коротких слова<br>Есть ручные переопределения параметров ссылки. |
| main.opts.part.range | фрагмент {from}–{to} | clip {from}–{to} | vgd-gui.rs:2347 — часть сводки<br>lowercase, без ограничений<br>Задан интервал «с / до» для скачивания части видео. |
| main.opts.part.range.start | начало | start | vgd-gui.rs:2347 — подстановка вместо пустого «с»<br>lowercase, 1 слово<br>Показывается в сводке, если граница «с» не задана. |
| main.opts.part.range.end | конец | end | vgd-gui.rs:2347 — подстановка вместо пустого «до»<br>lowercase, 1 слово<br>Показывается в сводке, если граница «до» не задана. |
| main.opts.part.audio | только звук | audio only | vgd-gui.rs:2350 — часть сводки; vgd-gui.rs:2427 — название строки карточки; vgd-gui.rs:2824 — подпись тумблера в подписках<br>lowercase, ≤1–2 коротких слова<br>Сохранять только звуковую дорожку; одна строка в трёх местах. |
| main.opts.part.tracks | микс → треки | mix → tracks | vgd-gui.rs:2353 — краткая форма в сводке (полное название строки — «микс → отдельные треки»)<br>lowercase, ≤1–2 коротких слова<br>Разрезание микса/альбома на отдельные треки. |
| main.opts.part.redownload | скачивать заново | re-download | vgd-gui.rs:2356 — часть сводки; vgd-gui.rs:2435 и 2625 — названия строк карточек (видео и музыка)<br>lowercase, ≤1–2 коротких слова<br>Игнорировать архив уже скачанного; одна строка в трёх местах. |
| main.opts.part.music_custom | свои настройки музыки | custom music settings | vgd-gui.rs:2359 — часть сводки<br>lowercase, без ограничений<br>Черновик музыкальных карточек отличается от общих настроек. |
| main.opts.reset | сбросить | reset | vgd-gui.rs:2392 — ссылка рядом с заголовком<br>lowercase, 1 слово<br>Вернуть параметры следующих ссылок к значениям по умолчанию. |
| main.opts.row.range | фрагмент | clip | vgd-gui.rs:2407 — название строки карточки<br>lowercase, 1 слово<br>Строка с полями «до — с» для скачивания части видео. |
| main.opts.row.range.tip | скачать только часть видео: время «с» и «до» — 1:30, 01:02:03 или секунды. пустое поле — с начала / до конца. края режутся точно по кадру. | download a clip: set «from» and «to» — use 1:30, 01:02:03 or seconds. leave blank — use the start / end of the video. cuts are frame-accurate. | vgd-gui.rs:2407 — HelpTip строки «фрагмент»<br>lowercase, без ограничений<br>Форматы времени и поведение пустых полей. |
| main.opts.range.to | до | to | vgd-gui.rs:2411 — плейсхолдер поля границы<br>lowercase, 1 слово<br>Конец фрагмента. |
| main.opts.range.from | с | from | vgd-gui.rs:2420 — плейсхолдер поля границы<br>lowercase, 1 слово<br>Начало фрагмента. |
| main.opts.row.audio.tip | для видео — сохранить только звук (формат как в «музыка»). | for video — save audio only (uses the «music» format). | vgd-gui.rs:2427 — HelpTip строки «только звук»<br>lowercase, без ограничений<br>Пояснение тумблера «только звук» в режиме видео. |
| main.opts.row.tracks | микс → отдельные треки | mix → tracks | vgd-gui.rs:2431 — название строки карточки (видео); vgd-gui.rs:2621 — название строки карточки (музыка)<br>lowercase, ≤1–2 коротких слова<br>Тумблер разрезания микса на треки; подписи HelpTip у видео и музыки разные (см. две строки ниже). |
| main.opts.row.tracks.tip.video | микс или альбом одним видео режется на треки: по главам youtube, а если их нет — по таймкодам в описании или в закреплённом комментарии. треки — в «музыка\<название видео>», формат как в настройках музыки, теги: альбом — название видео, номер, название трека, обложка. | split a video mix or album into tracks: use youtube chapters, or if there aren't any — use timestamps from the description or pinned comment. track folder — «музыка\<название видео>», files use your music format, with these tags: album — video title, plus track number, track title, and cover art. | vgd-gui.rs:2431 — HelpTip строки «микс → отдельные треки» (видео)<br>lowercase, без ограничений<br>Как режется и куда складываются треки. |
| main.opts.row.tracks.tip.music | микс или альбом одним видео режется на треки: по главам youtube, а если их нет — по таймкодам в описании или в закреплённом комментарии. треки — в «музыка\<название видео>». | split a video mix or album into tracks: use youtube chapters, or if there aren't any — use timestamps from the description or pinned comment. track folder — «музыка\<название видео>». | vgd-gui.rs:2621 — HelpTip строки «микс → отдельные треки» (музыка)<br>lowercase, без ограничений<br>Короткий вариант подсказки для музыкальной карточки. |
| main.opts.row.redownload.tip | игнорирует историю скачанного и перезаписывает файл, даже если он уже есть в папке (удалённые файлы и другие форматы качаются сами и без этой галочки) | ignores download history and overwrites the file, even if it already exists (missing files and other formats are downloaded even when this is off) | vgd-gui.rs:2435, 2625 — HelpTip строки «скачивать заново» (одинаковый у видео и музыки)<br>lowercase, без ограничений<br>Пояснение тумблера повторного скачивания. |
| main.summary.edit.h264 | копия h.264 | h.264 copy | vgd-gui.rs:2730 — часть сводки под полем (summary)<br>lowercase, ≤1–2 коротких слова<br>В настройках включено создание копии для монтажа в h.264. |
| main.summary.edit.prores | копия prores | prores copy | vgd-gui.rs:2731 — часть сводки (summary)<br>lowercase, ≤1–2 коротких слова<br>Копия для монтажа в ProRes. |
| main.summary.edit.none | без копии для монтажа | no edit copy | vgd-gui.rs:2732 — часть сводки (summary)<br>lowercase, без ограничений<br>Копирование для монтажа выключено. |
| main.summary.fps | до {n} fps | up to {n} fps | vgd-gui.rs:2735 — часть сводки (summary); vgd-gui.rs:4264 — часть preset_summary<br>lowercase, без ограничений<br>Ограничение частоты кадров. |
| main.summary.sort | категория / канал | category / channel | vgd-gui.rs:2738 — часть сводки (summary)<br>lowercase, ≤1–2 коротких слова<br>Автоматическая раскладка по категориям/каналам включена. |

### Карточки параметров музыки (две карточки на главной)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.music.summary | музыка  ·  пресет {preset}  ·  теги и обложки  ·  {folder} | music  ·  {preset} preset  ·  tags and cover art  ·  {folder} | vgd-gui.rs:2581 — сводка под полем (music_summary; в исходнике двойные пробелы вокруг «·»)<br>lowercase, без ограничений<br>Кратко о музыкальных настройках: пресет и папка. |
| main.music.row.format | формат файла | file format | vgd-gui.rs:2596 — название строки карточки 1<br>lowercase, ≤1–2 коротких слова<br>Выбор формата готового файла. |
| main.music.row.format.tip | формат готового файла. «авто» — нативный поток источника без перекодирования; flac — честный lossless; mp3 320 и opus — если нужен маленький файл. набор зависит от пресета. | output format. «auto» — keep the source stream without re-encoding; flac — genuine lossless; mp3 320 and opus — smaller files. available formats depend on the preset. | vgd-gui.rs:2596 — HelpTip строки «формат файла»<br>lowercase, без ограничений<br>Пояснение форматов и их зависимости от пресета. |
| main.music.format.auto | авто | auto | vgd-gui.rs:2599, 2603, 2608 — сегменты формата файла (есть во всех пресетах)<br>lowercase, 1 слово<br>Нативный поток без перекодирования. |
| main.music.row.lyrics | тексты песен (.lrc) | lyrics (.lrc) | vgd-gui.rs:2617 — название строки карточки 1<br>lowercase, ≤1–2 коротких слова<br>Тумблер сохранения текстов песен. |
| main.music.row.lyrics.tip | найденный текст сохраняется рядом с треком (.lrc) и записывается внутрь файла, если формат это поддерживает. | save lyrics alongside the track (.lrc), and embed them too if the format supports it. | vgd-gui.rs:2617 — HelpTip строки «тексты песен (.lrc)»<br>lowercase, без ограничений<br>Пояснение тумблера текстов. |
| main.music.row.noflac | если нет flac | if no flac | vgd-gui.rs:2638, 2649 — название строки карточки 2 (в «среднем» и остальных пресетах)<br>lowercase, ≤1–2 коротких слова<br>Что делать, когда lossless не найден. |
| main.music.noflac.tip.medium | пресет «средний» всегда берёт лучший lossy без перекодирования — отдельно выбирать нечего. | the «medium» preset always keeps the best lossy source without re-encoding — no extra setting needed. | vgd-gui.rs:2638 — HelpTip строки «если нет flac» (пресет «средний»)<br>lowercase, без ограничений<br>Пояснение вместо сегментов выбора. |
| main.music.noflac.badge | как у пресета | preset default | vgd-gui.rs:2639 — бейдж StatusBadge::Neutral в строке «если нет flac» (пресет «средний»)<br>lowercase, ≤1–2 коротких слова<br>Значение берётся у пресета, выбор недоступен. |
| main.music.noflac.tip.hires | hi-res по умолчанию — «пропускать»: честный отказ «честный FLAC не найден». для этой загрузки можно разрешить «лучший lossy» — тогда при неудаче поиска возьмётся лучший нативный mp3/aac без фейкового апконверта во FLAC. | hi-res default — «skip»: it reports «no genuine flac found». pick «best lossy» for this download — if lossless is unavailable it keeps the best native mp3/aac without converting it to fake flac. | vgd-gui.rs:2645 — HelpTip строки «если нет flac» (пресет hi-res)<br>lowercase, без ограничений<br>Пояснение поведения hi-res по умолчанию. |
| main.music.noflac.tip.other | честного FLAC нигде нет: «лучший lossy» — забрать лучший нативный mp3/aac без фейкового апконверта во FLAC; «пропускать» — не качать и написать об этом в журнале. | no genuine flac available: «best lossy» — keep the best native mp3/aac without converting it to fake flac; «skip» — skip the download and log it. | vgd-gui.rs:2647 — HelpTip строки «если нет flac» (пресет «высокий»/«свой»)<br>lowercase, без ограничений<br>Пояснение вариантов «лучший lossy» и «пропускать». |
| main.music.noflac.lossy | лучший lossy | best lossy | vgd-gui.rs:2654 — сегмент строки «если нет flac»<br>lowercase, ≤1–2 коротких слова<br>Взять лучший нативный lossy вместо отсутствующего FLAC. |
| main.music.noflac.skip | пропускать | skip | vgd-gui.rs:2655 — сегмент строки «если нет flac»<br>lowercase, 1 слово<br>Не качать, если FLAC не найден. |
| main.music.row.verify | проверка звука и спектра | audio & spectrum verification | vgd-gui.rs:2662 — название строки карточки 2<br>lowercase, без ограничений<br>Тумблер анти-фейк проверки. |
| main.music.row.verify.tip | отпечаток (~0,7 с на трек) отсекает каверы и чужие записи, спектральная проверка — фейковые «FLAC», собранные из mp3. | fingerprinting (~0,7 s per track) filters out covers and mismatches, and the spectrum check flags fake lossless — «flac», transcoded from mp3. | vgd-gui.rs:2662 — HelpTip строки «проверка звука и спектра»<br>lowercase, без ограничений<br>Пояснение акустического отпечатка и спектральной проверки. |
| main.music.row.variants | фиты, ремиксы и каверы | feats, remixes & covers | vgd-gui.rs:2668 — название строки карточки 2<br>lowercase, без ограничений<br>Тумблер разрешения чужих версий трека. |
| main.music.row.variants.tip | если выключено — строго пропускает чужие фиты (with/feat), ремиксы, slowed и каверы, которых не было в запросе. | when off — skip features (with/feat), remixes, slowed versions and covers, unless you asked for them. | vgd-gui.rs:2669 — HelpTip строки «фиты, ремиксы и каверы»<br>lowercase, без ограничений<br>Что отсекается при выключенном тумблере. |
| main.music.row.uncensored | оригинал без цензуры | uncensored original | vgd-gui.rs:2677 — название строки карточки 2<br>lowercase, ≤1–2 коротких слова<br>Тумблер поиска версий без запикиваний. |
| main.music.row.uncensored.tip | для русских треков ищет версии без запикиваний мата в p2p и ранних заливах в обход цензуры стримингов. | for russian tracks look for originals without bleeped swearing on p2p and in early uploads that predate streaming censorship. | vgd-gui.rs:2678 — HelpTip строки «оригинал без цензуры»<br>lowercase, без ограничений<br>Пояснение тумблера. |
| main.music.row.layout | структура папки | folder layout | vgd-gui.rs:2684 — название строки карточки 2<br>lowercase, ≤1–2 коротких слова<br>Как раскладывать скачанные треки по папкам. |
| main.music.row.layout.tip | как раскладывать скачанные треки: «плейлист» — <музыка>/<плейлист>, «артист / альбом» — <музыка>/<артист>/<альбом>, «в одну» — всё прямо в папку музыки. | how to organize downloaded tracks: «playlist» — <музыка>/<плейлист>, «artist / album» — <музыка>/<артист>/<альбом>, «flat» — everything goes straight into the music folder. | vgd-gui.rs:2684 — HelpTip строки «структура папки»<br>lowercase, без ограничений<br>Пояснение трёх схем раскладки. |
| main.music.layout.playlist | плейлист | playlist | vgd-gui.rs:2689 — сегмент «структура папки»<br>lowercase, 1 слово<br>Подпапка на каждый плейлист. |
| main.music.layout.artistalbum | артист / альбом | artist / album | vgd-gui.rs:2690 — сегмент «структура папки»<br>lowercase, ≤1–2 коротких слова<br>Подпапки артист → альбом. |
| main.music.layout.flat | в одну | flat | vgd-gui.rs:2691 — сегмент «структура папки»<br>lowercase, ≤1–2 коротких слова<br>Все треки прямо в папку музыки. |
| main.music.row.folder | папка | folder | vgd-gui.rs:2696 — название строки музыкальной карточки; vgd-gui.rs:4411 — название строки в редакторе параметров ссылки (opts_editor)<br>lowercase, 1 слово<br>Куда складывать скачиваемое; одна строка в двух местах. |
| main.music.row.folder.tip | куда складывать музыку для этих ссылок. «другая…» меняет папку только для них; пусто — подпапка «Музыка» в папке загрузок. | where to save music for these links. «other…» changes the folder just for them; leave blank — use «Music» in the downloads folder. | vgd-gui.rs:2696 — HelpTip строки «папка» (музыкальная карточка)<br>lowercase, без ограничений<br>Пояснение выбора папки для этих ссылок. |
| main.folder.pick | другая… | other… | vgd-gui.rs:2697 — пилюля в музыкальной карточке; vgd-gui.rs:4416 — пилюля в редакторе параметров (opts_editor)<br>lowercase, 1 слово<br>Открыть диалог выбора папки для этих ссылок. |
| main.music.note | эти настройки — только для ссылок, добавленных сейчас; общие не меняются. | these settings — just for this batch, not future links; your defaults stay the same. | vgd-gui.rs:2711 — примечание внизу музыкальной карточки; vgd-gui.rs:4452 — примечание внизу карточки opts_editor (next)<br>lowercase, без ограничений<br>Разовые настройки, общие настройки программы не затрагиваются. |
| main.music.foldername | Музыка | Music | vgd-gui.rs:573 — имя подпапки по умолчанию (join("Музыка") в music_root)<br>имя папки на диске, с заглавной<br>Человекочитаемое имя создаваемой подпапки для музыки внутри папки загрузок. |

### Редактор параметров ссылки (opts_editor: «параметры» на главной в режиме видео и настройки карточки очереди)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.editor.row.preset | пресет | preset | vgd-gui.rs:4310 — название строки карточки<br>lowercase, 1 слово<br>Выбор сохранённого пресета для ссылки. |
| main.editor.row.preset.tip | набор настроек, сохранённый в «настройки → пресеты». «обычные» — текущие настройки программы. | a preset is a group of settings, saved in «settings → presets». «default» — use the current app settings. | vgd-gui.rs:4310 — HelpTip строки «пресет»<br>lowercase, без ограничений<br>Пояснение выбора пресета. |
| main.editor.preset.default | обычные | default | vgd-gui.rs:4311 — сегмент выбора пресета<br>lowercase, 1 слово<br>Использовать текущие настройки программы без пресета. |
| main.editor.row.music_format | формат музыки | audio format | vgd-gui.rs:4330 — название строки (карточка со звуком)<br>lowercase, ≤1–2 коротких слова<br>Формат звукового файла для ссылки. |
| main.editor.music.asis | как есть | as is | vgd-gui.rs:4332 — сегмент «формат музыки»; vgd-gui.rs:4281 — часть preset_summary (музыка в пресете)<br>lowercase, ≤1–2 коротких слова<br>Без перекодирования, нативный формат источника. |
| main.editor.music.mp3 | mp3 320 | mp3 320 | vgd-gui.rs:4333 — сегмент «формат музыки»<br>lowercase, ≤1–2 коротких слова<br>Кодировать в mp3 320 kbps. |
| main.editor.row.quality | качество | quality | vgd-gui.rs:4351 — название строки (только в редакторе карточки очереди; на главной качество — сегменты под полем)<br>lowercase, 1 слово<br>Максимальная высота видео для этой ссылки. |
| main.editor.row.fps | макс. fps | max. fps | vgd-gui.rs:4364 — название строки<br>lowercase, ≤1–2 коротких слова<br>Ограничение частоты кадров. |
| main.editor.row.edit | для монтажа | editing copy | vgd-gui.rs:4385 — название строки<br>lowercase, ≤1–2 коротких слова<br>Создание копии видео для видеоредактора. |
| main.editor.edit.instead | вместо оригинала | replace original | vgd-gui.rs:4389 — подпись у тумблера в строке «для монтажа»<br>lowercase, ≤1–2 коротких слова<br>Заменить исходный файл копией вместо сохранения обеих версий. |
| main.editor.edit.none | нет | none | vgd-gui.rs:4399 — сегмент «для монтажа»; vgd-gui.rs:389 — значение «нет» в выборе браузера (используется в gui/settings_ui.rs:1240, 1246)<br>lowercase, 1 слово<br>«Без копии для монтажа» / «не брать куки из браузера»; одна строка в двух местах. |
| main.editor.folder.reset | как обычно | use default | vgd-gui.rs:4412 — пилюля сброса своей папки в строке «папка»<br>lowercase, ≤1–2 коротких слова<br>Вернуть общую папку загрузок вместо своей для этой ссылки. |
| main.summary.subs | субтитры {langs} | subtitles {langs} | vgd-gui.rs:4287 — часть preset_summary<br>lowercase, без ограничений<br>В пресете включены субтитры с перечнем языков. |
| main.summary.music | музыка: {fmt} | music: {fmt} | vgd-gui.rs:4279 — часть preset_summary<br>lowercase, без ограничений<br>Формат музыки в пресете. |
| main.summary.edit.replace | сразу в {fmt} | save as {fmt} | vgd-gui.rs:4273 — часть preset_summary (edit_replace)<br>lowercase, без ограничений<br>В пресете видео сразу перекодируется в формат монтажа. |
| main.summary.edit.copy | копия {fmt} | {fmt} copy | vgd-gui.rs:4275 — часть preset_summary<br>lowercase, без ограничений<br>В пресете сохраняется отдельная копия для монтажа. |
| main.summary.chapters | главы | chapters | vgd-gui.rs:4293 — часть preset_summary<br>lowercase, 1 слово<br>В пресете включено разбиение по главам. |
| main.summary.folder | папка {dir} | folder {dir} | vgd-gui.rs:4295 — часть preset_summary<br>lowercase, без ограничений<br>Папка загрузок пресета. |

### Очередь

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.queue.title | очередь | queue | vgd-gui.rs:2526 — заголовок блока под полем ввода<br>lowercase, 1 слово<br>Список загрузок на главном экране. |
| main.queue.clear | убрать готовые | clear done | vgd-gui.rs:2529 — ссылка справа от заголовка<br>lowercase, ≤1–2 коротких слова<br>Очистить список от завершённых/отменённых/ошибочных карточек. |
| main.queue.empty | пусто — вставь ссылку выше или нажми «скачать» в браузере | empty — paste a link above or click «download» in your browser | vgd-gui.rs:2539 — пустое состояние очереди<br>lowercase, без ограничений<br>Очередь пуста: подсказка, как начать скачивание. |

### Карточки загрузок

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.stage.audio | звук | audio | vgd-gui.rs:407 — stage_name → статус карточки<br>lowercase, 1 слово<br>Этап: скачивается только аудиопоток. |
| main.stage.merge | склейка | merging | vgd-gui.rs:408 — stage_name → статус карточки<br>lowercase, 1 слово<br>Этап: склейка видео и звука. |
| main.stage.edit | перекодирование | encoding | vgd-gui.rs:409 — stage_name → статус карточки<br>lowercase, без ограничений<br>Этап: перекодирование (копия для монтажа и т.п.). |
| main.stage.subs | субтитры | subtitles | vgd-gui.rs:410 — stage_name → статус карточки<br>lowercase, без ограничений<br>Этап: скачивание субтитров. |
| main.stage.done | готово | done | vgd-gui.rs:411 — stage_name → статус карточки<br>lowercase, 1 слово<br>Загрузка успешно завершена. |
| main.stage.error | ошибка | error | vgd-gui.rs:412 — stage_name → статус карточки<br>lowercase, 1 слово<br>Загрузка не удалась. |
| main.stage.wait | ожидание | waiting | vgd-gui.rs:413 — stage_name → статус карточки<br>lowercase, 1 слово<br>Ожидание (например, лимит источника). |
| main.stage.cancel | отменено | canceled | vgd-gui.rs:414 — stage_name → статус карточки<br>lowercase, 1 слово<br>Загрузка отменена пользователем. |
| main.stage.queued | в очереди | queued | vgd-gui.rs:415 — stage_name → статус карточки<br>lowercase, ≤1–2 коротких слова<br>Ссылка ждёт свободной нити. |
| main.stage.paused | на паузе | paused | vgd-gui.rs:416 — stage_name → статус карточки<br>lowercase, ≤1–2 коротких слова<br>Загрузка приостановлена. |
| main.stage.prep | подготовка | preparing | vgd-gui.rs:417 — stage_name (значение по умолчанию) → статус карточки<br>lowercase, 1 слово<br>Начальный этап: разбор ссылки, выбор источника. |
| main.card.open.file | открыть файл | open file | vgd-gui.rs:4534 — тултип названия готовой загрузки (одиночный файл)<br>lowercase, ≤1–2 коротких слова<br>Щелчок по названию готовой карточки открывает файл. |
| main.card.open.folder | открыть папку | open folder | vgd-gui.rs:4532 — тултип названия готовой загрузки (плейлист/коллекция)<br>lowercase, ≤1–2 коротких слова<br>Щелчок по названию открывает папку с файлами. |
| main.card.cancel | отменить | cancel | vgd-gui.rs:4558 — тултип иконки-крестика (в очереди/запущено/на паузе)<br>lowercase, 1 слово<br>Отменить активную загрузку. |
| main.card.resume | продолжить | resume | vgd-gui.rs:4562 — тултип иконки ▶ у карточки на паузе<br>lowercase, 1 слово<br>Продолжить докачку с того же места. |
| main.card.pause | пауза — потом продолжится с того же места | pause — resume from the same spot later | vgd-gui.rs:4568 — тултип иконки ⏸<br>lowercase, без ограничений<br>Приостановить загрузку. |
| main.card.opts | свои настройки для этой ссылки | custom settings for this link | vgd-gui.rs:4576 — тултип шестерёнки карточки<br>lowercase, без ограничений<br>Открыть персональные параметры этой загрузки. |
| main.card.opts.changed | свои настройки для этой ссылки (изменены) | custom settings for this link (edited) | vgd-gui.rs:4578 — тултип шестерёнки, если параметры отличаются от общих<br>lowercase, без ограничений<br>То же, с пометкой об изменениях. |
| main.card.move.down | ниже в очереди | move down | vgd-gui.rs:4583 — тултип иконки ▼<br>lowercase, ≤1–2 коротких слова<br>Сдвинуть карточку вниз по порядку. |
| main.card.move.up | выше в очереди | move up | vgd-gui.rs:4587 — тултип иконки ▲<br>lowercase, ≤1–2 коротких слова<br>Сдвинуть карточку вверх по порядку. |
| main.card.remove | убрать из списка | remove | vgd-gui.rs:4594 — тултип иконки-крестика у завершённой карточки<br>lowercase, ≤1–2 коротких слова<br>Убрать завершённую/ошибочную карточку из очереди. |
| main.card.retry | скачать заново (уже скачанное пропустится) | retry download (skips existing files) | vgd-gui.rs:4601 — тултип иконки ↻ у завершённой/ошибочной карточки<br>lowercase, без ограничений<br>Повторить отменённую или упавшую загрузку. |
| main.card.reveal.folder | открыть папку с файлами | open the folder with these files | vgd-gui.rs:4609 — тултип иконки-папки (плейлист/коллекция)<br>lowercase, без ограничений<br>Открыть папку, куда сложились файлы. |
| main.card.reveal.file | показать в папке | reveal file | vgd-gui.rs:4611 — тултип иконки-папки (одиночный файл)<br>lowercase, ≤1–2 коротких слова<br>Показать файл в Проводнике с выделением. |
| main.card.eta | осталось {eta} | {eta} left | vgd-gui.rs:4670 — часть строки прогресса карточки<br>lowercase, без ограничений<br>Оставшееся время загрузки. |

### Каскад

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.cascade.tip | попытки источников — показать/скрыть | source attempts — show/hide | vgd-gui.rs:4631 — тултип статуса-раскрывашки карточки (строка статуса «▾/▸ готово/ошибка…»)<br>lowercase, без ограничений<br>По щелчку на статус раскрывается цепочка попыток источников; сами строки «источник: причина» формируются в vgd::queue (другой файл). |

### Подписки

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.subs.checkall | проверить все | check all | vgd-gui.rs:2753 — пилюля в заголовке страницы<br>lowercase, ≤1–2 коротких слова<br>Запустить проверку всех подписок на новинки. |
| main.subs.add | добавить | add | vgd-gui.rs:2765 — кнопка справа от поля<br>lowercase, 1 слово<br>Добавить новую подписку (активна при корректной ссылке). |
| main.subs.add.placeholder | ссылка на канал или плейлист | channel or playlist link | vgd-gui.rs:2782 — плейсхолдер поля добавления<br>lowercase, без ограничений<br>Что вставить в поле: ссылка на канал/плейлист. |
| main.subs.hint | каналы и плейлисты (youtube, soundcloud, youtube music, tiktok…): программа качает только новые видео и треки. при первой проверке она запоминает, что уже есть, — старое не качается. | channels and playlists (youtube, soundcloud, youtube music, tiktok…): only new videos and tracks are downloaded. on the first check, the app records what's already there, without downloading it — only new uploads are downloaded. | vgd-gui.rs:2790–2791 — подпись-пояснение под строкой добавления<br>lowercase, без ограничений<br>Как работают подписки и первый запуск проверки. |
| main.subs.empty | пока нет подписок | no subscriptions | vgd-gui.rs:2798 — пустое состояние списка<br>lowercase, ≤1–2 коротких слова<br>Ни одной подписки не добавлено. |
| main.subs.remove | удалить подписку | unsubscribe | vgd-gui.rs:2812 — тултип иконки-крестика у подписки<br>lowercase, ≤1–2 коротких слова<br>Удалить подписку из списка. |
| main.subs.check | проверить сейчас | check now | vgd-gui.rs:2815 — тултип иконки ↻ у подписки<br>lowercase, ≤1–2 коротких слова<br>Проверить только эту подписку. |
| main.subs.maxage | не старше | max age | vgd-gui.rs:2826 — подпись сегментов возраста<br>lowercase, ≤1–2 коротких слова<br>Фильтр: качать только материалы не старше выбранного срока. |
| main.subs.maxage.all | всё | any | vgd-gui.rs:2827 — сегмент 0 дней<br>lowercase, 1 слово<br>Без ограничения по возрасту. |
| main.subs.maxage.days | {d} дн | {d} days | vgd-gui.rs:2827 — сегменты 7/30/90 дней<br>lowercase, ≤1–2 коротких слова<br>Срок в днях («7 дн», «30 дн», «90 дн»). |
| main.subs.row.onstart | проверять при запуске программы | check on startup | vgd-gui.rs:2841 — название строки карточки (HelpTip пустой)<br>lowercase, без ограничений<br>Тумблер: проверять подписки при каждом запуске. |
| main.subs.row.hourly | проверять каждый час, даже без окна | check hourly, even with the window closed | vgd-gui.rs:2847 — название строки карточки<br>lowercase, без ограничений<br>Настройка часовой проверки через планировщик Windows. |
| main.subs.row.hourly.tip | консольная vgd.exe sync проверяет подписки без окна. кнопка копирует команду для планировщика заданий windows: вставьте её в «командную строку» и нажмите enter. удалить задание: schtasks /delete /tn "Very Good Downloader" | the vgd.exe sync command checks subscriptions in the background. copy the windows task scheduler command here: paste it into «command prompt» and press enter. to remove the task: schtasks /delete /tn "Very Good Downloader" | vgd-gui.rs:2847 — HelpTip строки «проверять каждый час…»<br>lowercase, без ограничений<br>Инструкция по настройке часовой проверки и удалению задания. |
| main.subs.hourly.copy | скопировать команду | copy command | vgd-gui.rs:2848 — пилюля в строке «проверять каждый час…»<br>lowercase, ≤1–2 коротких слова<br>Скопировать команду schtasks в буфер обмена. |
| main.subs.ago.never | ещё не проверялась | never checked | vgd-gui.rs:4738 — ago() → подпись у подписки<br>lowercase, без ограничений<br>Подписка ещё ни разу не проверялась. |
| main.subs.ago.now | проверена только что | checked just now | vgd-gui.rs:4742 — ago()<br>lowercase, без ограничений<br>Проверка менее 90 секунд назад. |
| main.subs.ago.min | проверена {n} мин назад | checked {n} min ago | vgd-gui.rs:4743 — ago()<br>lowercase, без ограничений<br>Проверка N минут назад. |
| main.subs.ago.hour | проверена {n} ч назад | checked {n} hr ago | vgd-gui.rs:4744 — ago()<br>lowercase, без ограничений<br>Проверка N часов назад. |
| main.subs.ago.day | проверена {n} дн. назад | checked {n} d. ago | vgd-gui.rs:4745 — ago()<br>lowercase, без ограничений<br>Проверка N дней назад. |

### Журнал

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.log.search.placeholder | поиск в журнале — ctrl+f | search log — ctrl+f | vgd-gui.rs:3017 — плейсхолдер поля поиска<br>lowercase, без ограничений<br>Поле фильтра строк журнала (Ctrl+F открывает журнал с фокусом в нём). |
| main.log.empty | пока пусто — здесь появятся события и ошибки загрузки | nothing yet — download activity and errors will show up here | vgd-gui.rs:3059 — пустое состояние журнала<br>lowercase, без ограничений<br>Журнал ещё не содержит записей. |
| main.log.count | строк: {n} | lines: {n} | vgd-gui.rs:3097 — подпись в шапке журнала (без активного поиска)<br>lowercase, без ограничений<br>Общее число строк журнала. |
| main.log.found | найдено: {n} | matches: {n} | vgd-gui.rs:3099 — подпись в шапке журнала (с активным поиском)<br>lowercase, без ограничений<br>Сколько строк подходит под запрос; 0 подсвечивается предупреждением. |
| main.log.clear | очистить | clear | vgd-gui.rs:3108 — пилюля в шапке журнала<br>lowercase, 1 слово<br>Полностью очистить журнал. |
| main.log.copy | копировать | copy | vgd-gui.rs:3119 — пилюля в шапке журнала<br>lowercase, 1 слово<br>Скопировать выделенный фрагмент или весь видимый журнал. |
| main.log.nofound | ничего не найдено | no matches | vgd-gui.rs:3168 — пустой результат поиска в журнале<br>lowercase, без ограничений<br>Под запрос не подходит ни одна строка. |

### Трей

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.tray.open | Открыть | open | vgd-gui.rs:3461 — пункт нативного меню трея (make_tray)<br>нативное меню Windows; в оригинале с заглавной<br>Показать окно программы из трея. |
| main.tray.quit | Выход | quit | vgd-gui.rs:3462 — пункт нативного меню трея (make_tray)<br>нативное меню Windows; в оригинале с заглавной<br>Полностью выйти из программы (завершить загрузки). |

### Статус-бар, тосты и записи журнала (генерируются в этом файле)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.status.done | все загрузки завершены | all downloads complete | vgd-gui.rs:1752 — установка статуса; vgd-gui.rs:1516 — сравнение для сброса<br>lowercase, без ограничений<br>Статус-бар под очередью, когда все загрузки закончились и ошибок нет. |
| main.status.canceling | отменяю загрузку… | canceling download… | vgd-gui.rs:1555 — статус при отмене<br>lowercase, без ограничений<br>Пользователь нажал «отменить»; статус сбрасывается, когда очередь опустела (проверка starts_with("отменяю") в :1754). |
| main.status.updating | обновляю yt-dlp… | updating yt-dlp… | vgd-gui.rs:1613 — статус во время обновления<br>lowercase, без ограничений<br>Идёт самообновление yt-dlp. |
| main.status.updfail | не удалось обновить yt-dlp: {e} | couldn't update yt-dlp: {e} | vgd-gui.rs:1623 — статус при ошибке обновления<br>lowercase, без ограничений<br>Обновление yt-dlp завершилось ошибкой. |
| main.status.ytdlp | yt-dlp: {v} | yt-dlp: {v} | vgd-gui.rs:1815 — статус после проверки версии<br>lowercase, без ограничений<br>Краткий отчёт о версии yt-dlp. |
| main.status.ytdlp.missing | не найден | not found | vgd-gui.rs:773 — значение версии yt-dlp по умолчанию<br>lowercase, ≤1–2 коротких слова<br>Подставляется, если yt-dlp не найден: в статусе появится «yt-dlp: не найден». |
| main.status.spotify_ok | кнопки «скачать» в spotify готовы | spotify «download» buttons are ready | vgd-gui.rs:1801 — статус после установки кнопок<br>lowercase, без ограничений<br>Интеграция со Spotify установлена/восстановлена. |
| main.status.spotify_err | spotify: {e} | spotify: {e} | vgd-gui.rs:1805 — статус при ошибке Spotify<br>lowercase, без ограничений<br>Установка кнопок в Spotify не удалась. |
| main.status.sorting | ищу скачанные видео и узнаю их каналы… | scanning downloaded videos and looking up their channels… | vgd-gui.rs:1720 — статус начала раскладки<br>lowercase, без ограничений<br>Сбор файлов для раскладки по категориям. |
| main.status.sortfail | не удалось: {e} | failed: {e} | vgd-gui.rs:1734 — статус при ошибке раскладки<br>lowercase, без ограничений<br>Планирование раскладки не удалось. |
| main.status.sortnone | раскладывать нечего | nothing to organize | vgd-gui.rs:1841 — статус, когда раскладывать нечего<br>lowercase, без ограничений<br>В корне папки нет файлов программы для раскладки. |
| main.status.sortfound | найдено файлов для раскладки: {n} | files to organize: {n} | vgd-gui.rs:1847 — статус после планирования<br>lowercase, без ограничений<br>Сколько файлов будет перемещено; открывается окно подтверждения. |
| main.status.sortdone | разложено файлов: {n} | files organized: {n} | vgd-gui.rs:3315 — статус после перемещения<br>lowercase, без ограничений<br>Раскладка по категориям выполнена. |
| main.status.topics_saved | категории сохранены: {n} | categories saved: {n} | vgd-gui.rs:1703 — статус после сохранения категорий<br>lowercase, без ограничений<br>Редактор категорий сохранён. |
| main.status.subs_cmd_copied | команда скопирована — вставьте её в командную строку | command copied — paste it into command prompt | vgd-gui.rs:2850 — статус после копирования команды schtasks<br>lowercase, без ограничений<br>Подсказка, что делать со скопированной командой. |
| main.status.disco_subscribed | подписка на «{name}»: новые релизы будут качаться сами | subscribed to «{name}»: new releases will download automatically | vgd-gui.rs:1477 — статус после «подписаться» в дискографии<br>lowercase, без ограничений<br>Добавлена подписка на релизы исполнителя. |
| main.status.ext.clip | адрес {page} в буфере обмена — вставьте его в адресную строку браузера, включите «режим разработчика» и перетащите папку extension (путь — кнопкой «папка») | {page} copied — paste it into your browser's address bar, turn on «developer mode» and drag in the extension folder (for its path — click «folder») | vgd-gui.rs:2884 — статус-инструкция установки расширения (install_extension)<br>lowercase, без ограничений<br>Пошаговая инструкция установки расширения в Chromium-браузер. |
| main.status.ext.firefox_missing | расширение для firefox не найдено рядом с программой — переустановите программу | firefox extension not found next to the app — reinstall the app | vgd-gui.rs:2894 — статус-ошибка установки в Firefox<br>lowercase, без ограничений<br>.xpi-файл расширения не найден рядом с программой. |
| main.status.clip.copy | скопировано | copied | vgd-gui.rs:3142 — статус после копирования журнала<br>lowercase, 1 слово<br>Журнал скопирован в буфер обмена целиком. |
| main.status.clip.copy_sel | скопировано выделенное | selection copied | vgd-gui.rs:3129 — статус после копирования выделенного<br>lowercase, без ограничений<br>В буфер скопирован выделенный фрагмент журнала. |
| main.toast.done.title | Скачано | downloaded | vgd-gui.rs:1888 — заголовок Windows-уведомления (appinfo::toast)<br>заголовок уведомления Windows; в оригинале с заглавной<br>Уведомление об успешной загрузке (если включены уведомления). |
| main.toast.done.body | {title} · файлов: {n} | {title} · files: {n} | vgd-gui.rs:1889 — тело уведомления «Скачано»<br>lowercase, без ограничений<br>Название загрузки и число файлов. |
| main.toast.err.title | Не скачалось | download failed | vgd-gui.rs:1896 — заголовок Windows-уведомления<br>заголовок уведомления Windows; в оригинале с заглавной<br>Уведомление об ошибке, когда окно спрятано в трей. |
| main.toast.err.body | {title} · {err} | {title} · {err} | vgd-gui.rs:1897 — тело уведомления «Не скачалось»<br>lowercase, без ограничений<br>Название загрузки и текст ошибки. |
| main.log.spotify_repair | Ошибка: Spotify: {e} | error: Spotify: {e} | vgd-gui.rs:793, 1804 — строка журнала<br>lowercase, без ограничений<br>Ошибка восстановления кнопок в Spotify (пишется в журнал). |
| main.log.opener_err | Ошибка: {m} | error: {m} | vgd-gui.rs:1597 — строка журнала<br>lowercase, без ограничений<br>Префикс ошибки открытия файла/папки (текст {m} приходит из vgd::opener); статус-бар показывает тот же текст. |
| main.log.browser_added | Из браузера: ссылок {n} | from browser: {n} links | vgd-gui.rs:1835 — строка журнала<br>lowercase, без ограничений<br>Принята партия ссылок от расширения браузера. |
| main.log.folder_renamed | Папка «{orig}» переименована в «{name}». | folder «{orig}» renamed to «{name}». | vgd-gui.rs:1693 — строка журнала<br>lowercase, без ограничений<br>Переименование папки категории прошло успешно. |
| main.log.rename_failed | Не удалось переименовать папку «{orig}»: {e} | couldn't rename folder «{orig}»: {e} | vgd-gui.rs:1695 — строка журнала<br>lowercase, без ограничений<br>Переименование папки категории не удалось. |

### Инфо-диалоги (нативные окна rfd)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.dialog.update.title | Обновление | update | vgd-gui.rs:1609 — заголовок нативного окна (info)<br>заголовок нативного окна; в оригинале с заглавной<br>Окно при попытке обновить yt-dlp во время загрузок. |
| main.dialog.busy.text | Дождитесь окончания загрузок. | wait for downloads to finish. | vgd-gui.rs:1609, 1710 — текст нативного окна (info)<br>lowercase, без ограничений<br>Действие (обновление yt-dlp или раскладка) отложено до конца загрузок. |
| main.dialog.sort.title | Разложить | organize | vgd-gui.rs:1710, 1843 — заголовок нативного окна (info)<br>заголовок нативного окна; в оригинале с заглавной<br>Окно про раскладку по категориям. |
| main.dialog.sort.novideos | В корне папки нет неразложенных видео, скачанных программой. | in the top-level folder, there are no unsorted videos from this app. | vgd-gui.rs:1844 — текст нативного окна (info)<br>lowercase, без ограничений<br>Раскладывать нечего: пояснение вместо окна подтверждения. |

### Выбор по названию (каталог под полем ввода)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.catalog.loading | ищу в каталоге… | searching catalog… | vgd-gui.rs:1147 — подпись в карточке результатов<br>lowercase, без ограничений<br>Запрос к каталогу ещё выполняется. |
| main.catalog.prompt | что скачать? | what do you want to download? | vgd-gui.rs:1149 — подпись в карточке результатов<br>lowercase, без ограничений<br>Результаты каталога получены: приглашение выбрать. |
| main.catalog.hint.ctrlenter | ctrl+enter — сразу лучший трек | ctrl+enter — download the best match | vgd-gui.rs:1155 — бледная подпись справа в карточке<br>lowercase, без ограничений<br>Горячая клавиша мгновенной загрузки лучшего совпадения. |
| main.catalog.hide | скрыть список | hide list | vgd-gui.rs:1160 — тултип иконки-крестика карточки<br>lowercase, ≤1–2 коротких слова<br>Закрыть панель результатов для этого запроса. |
| main.catalog.err | каталог не ответил: {e}. ctrl+enter всё равно найдёт трек. | catalog didn't respond: {e}. ctrl+enter can still find the track. | vgd-gui.rs:1170 — подсказка-ошибка в карточке<br>lowercase, без ограничений<br>Каталог недоступен, но трек можно найти через ctrl+enter. |
| main.catalog.empty | в каталоге ничего не нашлось — ctrl+enter поищет трек по названию на youtube music и других. | no catalog matches — ctrl+enter will search by track name on youtube music and other sources. | vgd-gui.rs:1175 — подсказка пустого результата<br>lowercase, без ограничений<br>Каталог не дал совпадений. |
| main.catalog.sec.artists | исполнители | artists | vgd-gui.rs:1186 — заголовок секции результатов<br>lowercase, 1 слово<br>Секция исполнителей в результатах. |
| main.catalog.sec.albums | альбомы | albums | vgd-gui.rs:1187 — заголовок секции результатов; vgd-gui.rs:482 — чип фильтра в дискографии (с числом: «альбомы 5»)<br>lowercase, 1 слово<br>Секция альбомов / фильтр типа релиза; одна строка в двух местах. |
| main.catalog.sec.tracks | треки | tracks | vgd-gui.rs:1188 — заголовок секции результатов<br>lowercase, 1 слово<br>Секция треков в результатах. |
| main.catalog.tip.artist | дискография — выбрать, что скачать | discography — browse releases, then pick what to download | vgd-gui.rs:1228 — тултип строки исполнителя<br>lowercase, без ограничений<br>Щелчок откроет окно дискографии. |
| main.catalog.hover.artist | дискография › | discography › | vgd-gui.rs:1240 — надпись справа при наведении на исполнителя<br>lowercase, без ограничений<br>Визуальная подсказка действия над строкой исполнителя. |
| main.catalog.hover.download | ↓ скачать | ↓ download | vgd-gui.rs:1242 — надпись справа при наведении на альбом/трек<br>lowercase, ≤1–2 коротких слова<br>Визуальная подсказка действия над строкой альбома/трека. |
| main.catalog.more | ещё {hidden} | {hidden} more | vgd-gui.rs:1266 — пилюля «показать всё» внизу карточки<br>lowercase, ≤1–2 коротких слова<br>Раскрыть скрытые результаты (сколько именно скрыто). |

### Окно дискографии

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.disco.artist_placeholder | исполнитель | artist | vgd-gui.rs:1019, 3571 — имя окна до ответа каталога (open_disco)<br>lowercase, 1 слово<br>Название окна дискографии, пока не известен исполнитель. |
| main.disco.artist_link_err | не понял ссылку на исполнителя | couldn't read the artist link | vgd-gui.rs:1023 — ошибка разбора ссылки (artist_link)<br>lowercase, без ограничений<br>Ссылку на исполнителя не удалось разобрать. |
| main.disco.subtitle | дискография · папки «год - альбом» | discography · «year - album» folders | vgd-gui.rs:1320 — подпись под названием окна<br>lowercase, без ограничений<br>Пояснение, как лягут папки при скачивании релизов. |
| main.disco.close | закрыть | close | vgd-gui.rs:1326 — тултип иконки-крестика окна<br>lowercase, 1 слово<br>Закрыть окно дискографии. |
| main.disco.loading | загружаю релизы… | loading releases… | vgd-gui.rs:1337 — подпись загрузки в окне<br>lowercase, без ограничений<br>Список релизов ещё загружается. |
| main.disco.err | не вышло: {e} | couldn't load releases: {e} | vgd-gui.rs:1345 — подсказка-ошибка в окне<br>lowercase, без ограничений<br>Релизы получить не удалось. |
| main.disco.kind.singles | синглы | singles | vgd-gui.rs:484 — чип фильтра (с числом: «синглы 3»)<br>lowercase, 1 слово<br>Фильтр по типу релиза. |
| main.disco.kind.compilations | сборники | compilations | vgd-gui.rs:485 — чип фильтра (с числом: «сборники 2»)<br>lowercase, 1 слово<br>Фильтр по типу релиза. |
| main.disco.chip.live | концертные {n} | live {n} | vgd-gui.rs:1364 — чип фильтра концертных релизов<br>lowercase, ≤1–2 коротких слова<br>Показать/скрыть концертные релизы. |
| main.disco.chip.nodup | без повторов | dedupe | vgd-gui.rs:1368 — чип фильтра<br>lowercase, ≤1–2 коротких слова<br>Отсекать deluxe/remaster-дубли. |
| main.disco.chip.nodup.tip | deluxe, remaster, anniversary, clean — одна версия | deluxe, remaster, anniversary, clean — count as one version | vgd-gui.rs:1369 — тултип чипа «без повторов»<br>lowercase, без ограничений<br>Что считается повтором. |
| main.disco.mark.live | концертный | live | vgd-gui.rs:1399 — пометка релиза справа в списке<br>lowercase, 1 слово<br>Релиз концертный. |
| main.disco.mark.dup | другая версия | alt version | vgd-gui.rs:1402 — пометка релиза справа в списке<br>lowercase, ≤1–2 коротких слова<br>Deluxe/remaster-вариант того же альбома. |
| main.disco.selected | выбрано: {n} из {total} | selected: {n} of {total} | vgd-gui.rs:1427 — счётчик внизу окна<br>lowercase, без ограничений<br>Сколько релизов отмечено галочками. |
| main.disco.popular | популярное | top tracks | vgd-gui.rs:1443 — пилюля внизу окна<br>lowercase, 1 слово<br>Скачать 50 популярных треков исполнителя. |
| main.disco.popular.tip | 50 самых популярных треков одной папкой | 50 most popular tracks in one folder | vgd-gui.rs:1444 — тултип пилюли «популярное»<br>lowercase, без ограничений<br>Пояснение пилюли. |
| main.disco.subscribe | подписаться | subscribe | vgd-gui.rs:1450 — пилюля внизу окна<br>lowercase, 1 слово<br>Добавить исполнителя в подписки. |
| main.disco.subscribe.tip | новые релизы исполнителя будут качаться сами (вкладка «подписки») | new releases by this artist will download automatically («subscriptions» tab) | vgd-gui.rs:1452 — тултип пилюли «подписаться»<br>lowercase, без ограничений<br>Пояснение подписки на релизы. |

### Разложить и категории

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.sort.heading | разложить {n} файл(ов)? | organize {n} file(s)? | vgd-gui.rs:3259 — заголовок модального окна подтверждения<br>lowercase, без ограничений<br>Подтверждение перемещения скачанных файлов по категориям. |
| main.sort.hint | сначала посмотрите, куда что переедет | preview the moves, then confirm | vgd-gui.rs:3264 — подпись под заголовком окна<br>lowercase, без ограничений<br>Приглашение сверить список перемещений. |
| main.sort.move | переместить | move | vgd-gui.rs:3301 — основная кнопка окна<br>lowercase, 1 слово<br>Выполнить раскладку файлов. |
| main.sort.cancel | отмена | cancel | vgd-gui.rs:3304 — кнопка окна раскладки; vgd-gui.rs:3376 — кнопка редактора категорий<br>lowercase, 1 слово<br>Закрыть окно без действий; одна строка в двух окнах. |
| main.topics.title | категории | categories | vgd-gui.rs:3332 — заголовок редактора категорий<br>lowercase, 1 слово<br>Окно правил раскладки видео по папкам. |
| main.topics.desc | категория — это папка в папке загрузок. видео попадает в неё, если в названии, тегах, нике канала или плейлисте есть её слова. при равенстве выигрывает категория выше. ничего не подошло — рубрика youtube (игры, музыка…) или «разное». | categories organize your downloads — one folder per category. videos go there if a keyword matches the title, tags, channel handle, or playlist. ties go to the category higher on the list. no match — use the youtube category (gaming, music…) or «other». | vgd-gui.rs:3335–3336 — пояснение в редакторе категорий<br>lowercase, без ограничений<br>Как работает раскладка по категориям. |
| main.topics.name.placeholder | название | name | vgd-gui.rs:3344 — плейсхолдер поля названия категории<br>lowercase, 1 слово<br>Имя категории (= имя папки). |
| main.topics.remove | удалить категорию | remove category | vgd-gui.rs:3346 — тултип иконки-крестика у категории<br>lowercase, ≤1–2 коротких слова<br>Удалить категорию из списка. |
| main.topics.up | выше | move up | vgd-gui.rs:3349 — пилюля подъёма категории<br>lowercase, 1 слово<br>Поднять приоритет категории (при равенстве слов выигрывает верхняя). |
| main.topics.words.placeholder | слова через запятую: edit, эдит, amv | comma-separated keywords: edit, эдит, amv | vgd-gui.rs:3356 — плейсхолдер поля ключевых слов<br>lowercase, без ограничений<br>По каким словам видео попадает в категорию. |
| main.topics.add | + категория | + category | vgd-gui.rs:3366 — пилюля добавления<br>lowercase, ≤1–2 коротких слова<br>Добавить новую категорию. |
| main.topics.defaults | стандартные | defaults | vgd-gui.rs:3369 — пилюля сброса к дефолту<br>lowercase, 1 слово<br>Вернуть исходный набор категорий. |
| main.topics.defaults.tip | вернуть категории, которые были при установке | restore the default categories, just as they were at setup | vgd-gui.rs:3369 — тултип пилюли «стандартные»<br>lowercase, без ограничений<br>Пояснение кнопки. |
| main.topics.save | сохранить | save | vgd-gui.rs:3373 — основная кнопка редактора<br>lowercase, 1 слово<br>Сохранить категории (и переименовать папки). |

### Диалог выхода

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.exit.title | идёт загрузка | download in progress | vgd-gui.rs:3403 — заголовок модального окна<br>lowercase, без ограничений<br>Окно появляется при закрытии окна во время загрузок (трей выключен). |
| main.exit.text | прервать её и выйти? уже скачанное сохранится, остальное докачается при следующем запуске. | stop the download and quit? what's already downloaded is kept, the rest resumes next time you open the app. | vgd-gui.rs:3407 — текст модального окна<br>lowercase, без ограничений<br>Пояснение, что произойдёт при выходе. |
| main.exit.yes | выйти | quit | vgd-gui.rs:3415 — основная кнопка окна<br>lowercase, 1 слово<br>Прервать загрузки и закрыть программу. |
| main.exit.no | остаться | stay | vgd-gui.rs:3421 — вторая кнопка окна<br>lowercase, 1 слово<br>Не выходить, продолжить загрузки. |

### Прочее (служебные русские строки в этом файле)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| main.opts.collapsed.marker | главная: параметры | главная: параметры | vgd-gui.rs:333 — константа OPTS_COLLAPSED (метка в settings.json → collapsed)<br>не отображается в UI; менять нельзя без миграции старых settings.json<br>В окне не рисуется, но хранится в пользовательском settings.json: отметка, что «параметры» на главной свёрнуты. |
| main.browser.file | файл… | file… | vgd-gui.rs:388 — browser_name (вариант выбора источника куки)<br>lowercase, ≤1–2 коротких слова<br>Отображается в выпадающем списке выбора браузера на странице настроек (gui/settings_ui.rs:1240, 1246). |
| main.log.color.prefixes | Ошибка / Внимание / Предупреждение / Скачано / Готово | error / caution / warning / downloaded / done | vgd-gui.rs:2910–2915 — префиксы для раскраски строк журнала (line_color)<br>префиксы сверки, не самостоятельные элементы<br>Строки журнала с этими началами красятся в цвет ошибки/предупреждения/успеха; сами тексты формируются в других файлах — при переводе сохранить согласованность префиксов. |

## 2. Desktop settings and appearance

### settings_ui.rs — вкладки, поиск, шапка

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.tab.general | общие | general | settings_ui.rs:25 — вкладка/чип<br>lowercase, коротко<br>Название вкладки настроек General; также фильтр-чип над телом настроек (ui_kit::FilterChips, :296–305) и префикс групп поиска «общие / …» |
| settings.tab.video | видео | video | settings_ui.rs:26 — вкладка/чип<br>lowercase, коротко<br>Вкладка Video; чип; префикс групп поиска «видео / …» |
| settings.tab.music | музыка и источники | music | settings_ui.rs:27 — вкладка/чип<br>lowercase, коротко<br>Вкладка Music; чип; префикс групп поиска «музыка и источники / …» |
| settings.tab.accounts | аккаунты и доступ | accounts | settings_ui.rs:28 — вкладка/чип<br>lowercase, коротко<br>Вкладка Accounts; чип; префикс групп поиска «аккаунты и доступ / …» |
| settings.tab.appearance | вид и обновления | appearance | settings_ui.rs:29 — вкладка/чип<br>lowercase, коротко<br>Вкладка Appearance; чип; префикс групп поиска «вид и обновления / …»; открывается при переходе из расширения |
| settings.page.title | настройки | settings | settings_ui.rs:285 — PageHeader (заголовок страницы); appearance.rs:360,369 — песочница навигации (подпись-пилюля)<br>lowercase, коротко<br>Заголовок страницы настроек; строка также совпадает с подписью навигационной пилюли (мастер-определение — в навигации app.rs, блок 1) |
| settings.search.placeholder | поиск по настройкам… | search settings… | settings_ui.rs:290 — плейсхолдер SearchBar<br>lowercase, без ограничений<br>Плейсхолдер строки поиска по настройкам |
| settings.search.empty | ничего не нашлось — попробуйте другое слово | no matches — try a different term | settings_ui.rs:313 — hint (подсказка)<br>lowercase, без ограничений<br>Сообщение, когда поиск по настройкам не дал результатов |
| settings.footer | {APP_NAME} {APP_VERSION} · yt-dlp + ffmpeg · настройки сохраняются сразу | {APP_NAME} {APP_VERSION} · yt-dlp + ffmpeg · changes are saved automatically | settings_ui.rs:385 — подпись внизу страницы<br>lowercase, без ограничений<br>Служебная строка под настройками: версия приложения и напоминание об автосохранении |
| settings.jump.accounts.group | аккаунты и доступ / вход в сервисы | accounts / sign-in | settings_ui.rs:222 — цель перехода (составная группа поиска)<br>lowercase, без ограничений<br>Строка-цель для подсветки/скролла к группе «вход в сервисы» из шпаргалки (music_guide::GoAccounts); та же строка появляется как заголовок группы в результатах поиска |
| settings.jump.integrations.group | вид и обновления / интеграции | appearance / integrations | settings_ui.rs:239 — цель перехода (составная группа поиска)<br>lowercase, без ограничений<br>Переход к группе «интеграции» (например, из окна расширения) |
| settings.jump.extension | расширение браузера | browser extension | settings_ui.rs:240 (метка перехода), 1944 (indexed_row — название строки)<br>lowercase, коротко<br>Метка скролла к строке «расширение браузера» и её название в списке настроек |
| settings.group.vitriny.marker | витрины | tracklist-only | settings_ui.rs:369 — сравнение group.contains("витрины")<br>lowercase, ≤1–2 коротких слова<br>Фрагмент составной группы «аккаунты и доступ / витрины только со списками треков» (:2112); по нему включается lists_open при переходе из поиска |
| settings.badge.login_ok | вход выполнен | signed in | settings_ui.rs:193 (account_badge), 931 (список приоритетов), 1027 (vk), 1062 (яндекс музыка) — бейдж<br>lowercase, ≤1–2 коротких слова<br>Зелёный бейдж «успешный вход» у аккаунтов и источников |
| settings.badge.waiting_browser | жду браузер… | waiting… | settings_ui.rs:195 (account_badge) — бейдж<br>lowercase, ≤1–2 коротких слова<br>Жёлтый бейдж ожидания входа через браузер (до 180 с) |
| settings.badge.need_extension | нужно расширение | extension needed | settings_ui.rs:197 (account_badge), 2145 (витрины) — бейдж<br>lowercase, ≤1–2 коротких слова<br>Жёлтый бейдж: браузерное расширение не установлено |
| settings.badge.no_login | нет входа | signed out | settings_ui.rs:199 (account_badge), 928 (список приоритетов), 1029 (vk), 1064 (яндекс музыка), 1527 (soulseek) — бейдж<br>lowercase, ≤1–2 коротких слова<br>Серый бейдж «нет авторизации»; кликабельный у источников списка приоритетов (открывает соответствующий аккаунт) |
| settings.row.yandex.name | яндекс музыка | yandex music | settings_ui.rs:207 (open_account_source — метка перехода), 1053 (indexed_row — название)<br>lowercase, коротко<br>Строка аккаунта Яндекс Музыки; также цель перехода из шпаргалки |
| settings.row.zvuk.name | звук (токен) | zvuk (token) | settings_ui.rs:211 (open_account_source — метка), 1794 (indexed_row — название)<br>lowercase, коротко<br>Строка источника «Звук» с токеном; цель перехода из шпаргалки |
| settings.row.lists.source_placeholder | {имя сервиса} | {имя сервиса} | settings_ui.rs:2131 (indexed_row — название: account.name.to_lowercase())<br>lowercase, коротко<br>Витрины: названия сервисов (др. язык — внешние данные vgd::accounts::ACCOUNTS) |

### settings_ui.rs — вкладка «общие»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.section.general.saving | сохранение | saving | settings_ui.rs:414 — заголовок секции<br>lowercase, коротко<br>Секция «сохранение» на вкладке «общие» |
| settings.row.folder.name | папка загрузок | download folder | settings_ui.rs:419 (indexed_row — название + caption-путь); appearance.rs:331 (песочница)<br>lowercase, коротко<br>Строка с папкой сохранения загрузок |
| settings.row.folder.keywords | куда сохраняются новые загрузки | where new downloads are saved | settings_ui.rs:420 — HelpTip/ключевые слова поиска<br>lowercase, без ограничений<br>Подсказка строки «папка загрузок» |
| settings.btn.open | открыть | open | settings_ui.rs:423 (папка загрузок), 2149 (витрины); appearance.rs:335 (песочница) — кнопка<br>lowercase, коротко<br>Открыть папку загрузок / сайт витрины |
| settings.btn.pick | выбрать | choose | settings_ui.rs:427; appearance.rs:338 — кнопка<br>lowercase, коротко<br>Диалог выбора папки загрузок |
| settings.row.sort_folders.name | раскладывать по папкам категория / канал | sort into folders by category / channel | settings_ui.rs:435 — indexed_row — название<br>lowercase, коротко<br>Переключатель сортировки файлов по папкам |
| settings.row.sort_folders.keywords | категория выбирается по ключевым словам, тегам, каналу и плейлисту | categories are based on keywords, tags, channel and playlist | settings_ui.rs:436 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка переключателя сортировки |
| settings.row.topics.name | категории и уже скачанное | categories and existing downloads | settings_ui.rs:445 — indexed_row — название<br>lowercase, коротко<br>Строка управления категориями и разбором уже скачанных файлов |
| settings.row.topics.keywords | настройте категории или разложите уже скачанные файлы после предпросмотра плана | edit categories or preview the plan before organizing existing downloads | settings_ui.rs:446 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка строки категорий |
| settings.btn.sort_existing | разложить… | organize… | settings_ui.rs:449 — кнопка<br>lowercase, коротко<br>Запуск разбора уже скачанных файлов по категориям |
| settings.btn.topics | категории… | categories… | settings_ui.rs:456 — кнопка<br>lowercase, коротко<br>Открыть диалог категорий |
| settings.row.playlists.name | плейлисты и каналы целиком | download full playlists and channels | settings_ui.rs:464 — indexed_row — название<br>lowercase, коротко<br>Переключатель: скачивать плейлисты/каналы целиком |
| settings.row.playlists.keywords | выключено — из ссылки с плейлистом берётся только само видео | when off — a playlist link with a video downloads only that video | settings_ui.rs:465 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка переключателя плейлистов |
| settings.row.source_log.name | файл «откуда скачано» | «download sources» report | settings_ui.rs:474 — indexed_row — название<br>lowercase, коротко<br>Переключатель ведения файла-отчёта об источнике |
| settings.row.source_log.keywords | рядом появляется «_откуда скачано.txt» с именем файла, сайтом и исходной ссылкой | saves «_откуда скачано.txt» alongside downloads with the filename, site and original link | settings_ui.rs:475 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка: содержимое файла «_откуда скачано.txt» |
| settings.section.general.presets | пресеты | presets | settings_ui.rs:483 — заголовок секции<br>lowercase, коротко<br>Секция пользовательских пресетов качества |
| settings.btn.delete | удалить | delete | settings_ui.rs:494 (пресет); appearance.rs:196 (своё тему) — кнопка<br>lowercase, коротко<br>Удалить пресет / свою тему (в теме — двухшаговое подтверждение) |
| settings.btn.use_current | взять текущие | use current | settings_ui.rs:497 — кнопка<br>lowercase, коротко<br>Записать в пресет текущие значения параметров |
| settings.row.preset_save.name | сохранить текущие как пресет | save current settings as a preset | settings_ui.rs:513 — indexed_row — название<br>lowercase, коротко<br>Строка создания пресета из текущих настроек |
| settings.row.preset_save.keywords | пресет можно выбрать в параметрах на главной или у отдельной ссылки в очереди | pick a preset in the main screen options or for an individual link in the queue | settings_ui.rs:514 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка: где применяются пресеты |
| settings.btn.save | сохранить | save | settings_ui.rs:518 (пресет); appearance.rs:407 (название темы) — кнопка<br>lowercase, коротко<br>Сохранить пресет / переименовать тему |
| settings.placeholder.name | название | name | settings_ui.rs:539 (поле имени пресета); appearance.rs:406 (row «название»), 413 (плейсхолдер поля темы)<br>lowercase, коротко<br>Плейсхолдер/название поля имени (пресет, тема) |
| settings.section.general.window | окно и система | window and system | settings_ui.rs:547 — заголовок секции<br>lowercase, коротко<br>Секция поведения окна и интеграции с Windows |
| settings.row.clipboard.name | предлагать скачать скопированную ссылку | offer to download copied links | settings_ui.rs:551 — indexed_row — название<br>lowercase, коротко<br>Переключатель наблюдения за буфером обмена |
| settings.row.clipboard.keywords | на главной появится предложение скачать новую ссылку из буфера обмена | the main screen offers to download new links from the clipboard | settings_ui.rs:552 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка переключателя буфера обмена |
| settings.row.notify_done.name | уведомление, когда скачалось | when a download finishes, send a notification | settings_ui.rs:561 — indexed_row — название<br>lowercase, коротко<br>Переключатель уведомлений Windows по завершении загрузки |
| settings.row.notify_done.keywords | уведомление windows; щелчок открывает папку с файлом | windows notification; click to open the file's folder | settings_ui.rs:562 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка переключателя уведомлений |
| settings.row.tray.name | закрывать в трей | close to tray | settings_ui.rs:571 — indexed_row — название<br>lowercase, коротко<br>Переключатель сворачивания в трей |
| settings.row.tray.keywords | крестик прячет окно к часам, а загрузки и приём ссылок продолжаются | closing the window hides it in the system tray, downloads and incoming links keep working | settings_ui.rs:572 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка переключателя трея |
| settings.row.autostart.name | запускать при входе в windows | start at windows sign-in | settings_ui.rs:581 — indexed_row — название<br>lowercase, коротко<br>Переключатель автозапуска с Windows |
| settings.row.autostart.keywords | программа стартует в трее без открытия окна | starts in the tray without opening the window | settings_ui.rs:582 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка автозапуска |

### settings_ui.rs — вкладка «видео»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.section.video.quality | качество и монтаж | quality and editing | settings_ui.rs:597 — заголовок секции<br>lowercase, коротко<br>Секция качества видео и монтажных копий |
| settings.row.quality.name | качество | quality | settings_ui.rs:601 — indexed_row — название<br>lowercase, коротко<br>Сегмент выбора максимальной высоты кадра (360p…макс.) |
| settings.row.quality.keywords | по меньшей стороне кадра; если нужного разрешения нет, берётся ближайшее ниже | based on the shorter side of the frame; if that resolution isn't available, use the next lower one | settings_ui.rs:602 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка выбора качества |
| settings.row.fps.name | макс. fps | max. fps | settings_ui.rs:615 — indexed_row — название<br>lowercase, коротко<br>Сегмент лимита частоты кадров |
| settings.row.fps.keywords | если нужной частоты нет, видео пересчитывается в h.264 mp4 | if the requested frame rate isn't available, re-encode as h.264 mp4 | settings_ui.rs:616 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка лимита fps |
| settings.opt.none | нет | none | settings_ui.rs:625 (вариант «макс. fps»), 643 (вариант «копия для монтажа») — опция сегмента<br>lowercase, ≤1–2 коротких слова<br>Значение «выключено» в сегментах fps и монтажной копии |
| settings.row.edit_copy.name | копия для монтажа | editing copy | settings_ui.rs:638 — indexed_row — название<br>lowercase, коротко<br>Сегмент: создавать h.264/prores-копию для монтажа |
| settings.row.edit_copy.keywords | рядом с оригиналом создаётся h.264 mp4 или prores mov; hdr переводится в sdr | create an h.264 mp4 or prores mov alongside the original; convert hdr to sdr | settings_ui.rs:639 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка монтажной копии |
| settings.row.edit_replace.name | вместо оригинала | replace original | settings_ui.rs:654 — indexed_row — название<br>lowercase, коротко<br>Переключатель: не сохранять исходный mkv, только монтажную версию |
| settings.row.edit_replace.keywords | сохранить только выбранную монтажную версию без исходного mkv | keep only the editing copy and discard the original mkv | settings_ui.rs:655 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка переключателя |
| settings.row.cover.name | обложка .jpg | .jpg thumbnail | settings_ui.rs:665 — indexed_row — название<br>lowercase, коротко<br>Переключатель сохранения обложки |
| settings.row.cover.keywords | сохранить картинку-обложку рядом с видео | save the thumbnail alongside the video | settings_ui.rs:666 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка обложки |
| settings.row.subs.name | субтитры | subtitles | settings_ui.rs:675 — indexed_row — название<br>lowercase, коротко<br>Переключатель скачивания субтитров + поле языков |
| settings.row.subs.keywords | языки через запятую; автосубтитры берутся только на языке оригинала | comma-separated languages; auto-generated subtitles are only available in the original language | settings_ui.rs:676 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка субтитров |
| settings.row.auto_subs.name | автосубтитры (язык оригинала) | auto subtitles (original language) | settings_ui.rs:693 — indexed_row — название<br>lowercase, коротко<br>Переключатель автоматических субтитров |
| settings.row.auto_subs.keywords | сохранять автоматические субтитры языка оригинала | save auto-generated subtitles in the original language | settings_ui.rs:694 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка автосубтитров |
| settings.row.sponsorblock.name | вырезать рекламу (sponsorblock) | remove sponsor segments (sponsorblock) | settings_ui.rs:704 — indexed_row — название<br>lowercase, коротко<br>Переключатель SponsorBlock |
| settings.row.sponsorblock.keywords | вырезать спонсорские вставки и саморекламу по базе sponsorblock для youtube | remove sponsorships and self-promotion using sponsorblock's youtube database | settings_ui.rs:705 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка SponsorBlock |
| settings.row.split_chapters.name | разбить по главам | split by chapter | settings_ui.rs:714 — indexed_row — название<br>lowercase, коротко<br>Переключатель разбиения по главам |
| settings.row.split_chapters.keywords | сохранить каждую главу отдельным файлом в папке рядом с видео | save each chapter as a separate file in a folder next to the video | settings_ui.rs:715 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка разбиения по главам |

### settings_ui.rs — вкладка «музыка и источники»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.section.music.format | формат и файлы | format and files | settings_ui.rs:726 — заголовок секции<br>lowercase, коротко<br>Секция музыкального формата и файлов |
| settings.row.music_format.name | формат | format | settings_ui.rs:730 — indexed_row — название<br>lowercase, коротко<br>Сегмент выбора аудиоформата |
| settings.row.music_format.keywords | «как есть» — лучший звук без перекодирования; mp3 320 и m4a — для совместимости | «as is» — keep the best audio without re-encoding; mp3 320 and m4a — for compatibility | settings_ui.rs:731 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка выбора формата |
| settings.opt.as_is | как есть | as is | settings_ui.rs:735 — опция сегмента «формат»<br>lowercase, ≤1–2 коротких слова<br>Формат «без перекодирования» (best) |
| settings.row.track_numbers.name | номер трека в имени файла | track number in filename | settings_ui.rs:746 — indexed_row — название<br>lowercase, коротко<br>Переключатель нумерации треков в имени файла |
| settings.row.track_numbers.keywords | «01 - исполнитель - название» сохраняет порядок плейлиста в любой папке | «01 - artist - title» keeps playlist order in any folder | settings_ui.rs:747 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка нумерации |
| settings.row.lyrics.name | тексты песен | lyrics | settings_ui.rs:756 — indexed_row — название<br>lowercase, коротко<br>Переключатель сохранения текстов песен |
| settings.row.lyrics.keywords | сохранить текст внутри файла и .lrc рядом с ним | embed lyrics in the file and save a .lrc alongside it | settings_ui.rs:757 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка текстов песен |
| settings.row.music_verify.name | сверять замену по звуку | verify replacement audio | settings_ui.rs:766 — indexed_row — название<br>lowercase, коротко<br>Переключатель акустической сверки замены с отрывком Deezer |
| settings.row.music_verify.keywords | сравнить найденный трек с 30-секундным отрывком оригинала deezer | compare the match against a 30-second clip of the original from deezer | settings_ui.rs:767 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка акустической сверки |
| settings.row.anti_fake_flac.name | отсеивать фейковый flac | reject fake flac | settings_ui.rs:776 — indexed_row — название<br>lowercase, коротко<br>Переключатель анти-фейк проверки спектра |
| settings.row.anti_fake_flac.keywords | проверяет спектр высоких частот и пропускает пережатые из mp3 файлы, продолжая поиск настоящего lossless | checks the high-frequency spectrum and skips files transcoded from mp3, then keeps looking for genuine lossless | settings_ui.rs:777 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка анти-фейк |
| settings.row.replace_missing.name | искать замену недоступным трекам | find replacements for unavailable tracks | settings_ui.rs:786 — indexed_row — название<br>lowercase, коротко<br>Переключатель поиска замены на других сервисах |
| settings.row.replace_missing.keywords | искать трек на других поддерживаемых сервисах, если оригинал недоступен | if the original is unavailable, search other supported services for the track | settings_ui.rs:787 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка поиска замены |
| settings.row.replace_dir.name | замены — в отдельную папку | replacements — separate folder | settings_ui.rs:800 — indexed_row — название<br>lowercase, коротко<br>Переключатель отдельной папки для замен |
| settings.row.replace_dir.keywords | класть найденные на других сервисах треки в «_из других мест» | put tracks found on other services in «_из других мест» | settings_ui.rs:801 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка отдельной папки замен |
| settings.section.music.priority | приоритет источников звука | audio source priority | settings_ui.rs:813 — заголовок секции<br>lowercase, коротко<br>Секция каскада источников музыки |
| settings.row.custom_priority.name | свой список приоритетов | custom source order | settings_ui.rs:818 — indexed_row — название<br>lowercase, коротко<br>Переключатель ручного порядка источников |
| settings.row.custom_priority.keywords | строго следовать составу и порядку списка; без автоматического подъёма аккаунтов и p2p | use only the sources listed in this order; don't automatically bump accounts or p2p to the top | settings_ui.rs:819 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка ручного приоритета |
| settings.row.custom_priority.caption | ищет звук строго по вашему порядку, перебивая даже родной сервис | searches in your order, even ahead of the original service | settings_ui.rs:820 — indexed_caption_row — подпись под названием<br>lowercase, без ограничений<br>Подпись строки ручного приоритета |
| settings.badge.disabled | отключён | off | settings_ui.rs:926 — бейдж в списке источников<br>lowercase, ≤1–2 коротких слова<br>Источник исключён из своего списка приоритетов |
| settings.badge.lossless_only | только lossless | lossless only | settings_ui.rs:935 — бейдж в списке источников<br>lowercase, ≤1–2 коротких слова<br>Источник отдаёт только lossless и не участвует в lossy-загрузке |
| settings.badge.need_token | нужен токен | token needed | settings_ui.rs:938 — бейдж в списке источников (кликабельный)<br>lowercase, ≤1–2 коротких слова<br>«Звук» без токена; клик ведёт к строке ввода токена |
| settings.badge.ready | готов | ready | settings_ui.rs:941 — бейдж в списке источников<br>lowercase, ≤1–2 коротких слова<br>Источник готов к работе без входа |

### settings_ui.rs — вкладка «аккаунты и доступ»: вход в сервисы

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.section.accounts.login | вход в сервисы | sign-in | settings_ui.rs:1007 — заголовок секции (section_action с кнопкой шпаргалки)<br>lowercase, коротко<br>Секция авторизаций в сервисах |
| settings.row.vk.keywords | звук и поиск замены от вашего аккаунта; пароль вводится только на странице vk | audio and replacement search through your account; enter your password on vk only | settings_ui.rs:1019 — HelpTip/ключевые слова строки «vk»<br>lowercase, без ограничений<br>Подсказка аккаунта VK (название строки — латиница «vk») |
| settings.btn.vk.relogin | войти заново | reconnect | settings_ui.rs:1035 — кнопка<br>lowercase, коротко<br>Повторный вход в VK, когда уже был вход |
| settings.btn.vk.login | войти в vk | vk sign-in | settings_ui.rs:1037 — кнопка<br>lowercase, коротко<br>Первый вход в VK |
| settings.row.yandex.keywords | вход кодом на странице яндекса; с подпиской плюс доступны прямые треки и поиск замены | sign in with a code on yandex; a plus subscription enables direct downloads and replacement search | settings_ui.rs:1054 — HelpTip/ключевые строки «яндекс музыка»<br>lowercase, без ограничений<br>Подсказка аккаунта Яндекс Музыки |
| settings.btn.logout | выйти | sign out | settings_ui.rs:1070 (яндекс), 1189 (youtube/soundcloud/bandcamp) — кнопка<br>lowercase, коротко<br>Выход из аккаунта сервиса |
| settings.btn.yandex.login | войти в яндекс | yandex sign-in | settings_ui.rs:1078 — кнопка<br>lowercase, коротко<br>Запуск входа кодом в Яндекс |
| settings.log.yandex_code | Вход в Яндекс Музыку: код {code} — {url} | Yandex Music sign-in: code {code} — {url} | settings_ui.rs:1102 — журнал (Event::Log)<br>lowercase, без ограничений (в оригинале — с заглавной «В»)<br>Запись журнала при открытии страницы входа Яндекс с одноразовым кодом |
| settings.status.yandex.ok | яндекс музыка: вход выполнен | yandex music: signed in | settings_ui.rs:1109 — тост/статус<br>lowercase, без ограничений<br>Итог входа в Яндекс Музыку |
| settings.status.yandex.error | яндекс музыка: {error} | yandex music: {error} | settings_ui.rs:1110 — тост/статус<br>lowercase, без ограничений<br>Ошибка входа в Яндекс Музыку |
| settings.dialog.yandex_code.caption | введите этот код на странице яндекса: | enter this code on the yandex page: | settings_ui.rs:1130 — диалог кода Яндекса (подпись)<br>lowercase, без ограничений<br>Заголовок карточки с кодом входа |
| settings.dialog.yandex_code.open | открыть страницу | open page | settings_ui.rs:1135 — кнопка диалога<br>lowercase, коротко<br>Открыть страницу ввода кода Яндекса |
| settings.dialog.yandex_code.copy | копировать | copy | settings_ui.rs:1138 — кнопка диалога<br>lowercase, коротко<br>Копировать одноразовый код в буфер |
| settings.dialog.yandex_code.timer | код действует ещё {}:{:02} | code expires in {}:{:02} | settings_ui.rs:1146 — диалог кода Яндекса (обратный отсчёт)<br>lowercase, без ограничений<br>Оставшееся время жизни кода |
| settings.row.youtube.name | youtube и youtube music | youtube and youtube music | settings_ui.rs:1161 — indexed_row — название<br>lowercase, коротко<br>Строка аккаунта YouTube/YouTube Music (латиница; в оригинале не переводится) |
| settings.btn.login_browser | войти через браузер | browser sign-in | settings_ui.rs:1197 — кнопка<br>lowercase, коротко<br>Запуск входа через расширение/браузер для youtube, soundcloud, bandcamp |
| settings.row.cookies.name | куки для 18+ и закрытых | cookies for 18+ and private videos | settings_ui.rs:1233 — indexed_row — название<br>lowercase, коротко<br>Выбор источника кук для закрытого контента |
| settings.row.cookies.keywords | берутся только при необходимости; firefox или cookies.txt обычно удобнее зашифрованных кук chrome | used only when needed; firefox or cookies.txt is usually easier than chrome's encrypted cookies | settings_ui.rs:1234 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка выбора кук |
| settings.dialog.cookies.title | Файл cookies.txt (формат Netscape) | cookies.txt file (netscape format) | settings_ui.rs:1252 — заголовок диалога выбора файла (rfd)<br>как есть (системный диалог, оригинал с заглавной «Ф»)<br>Диалог выбора файла cookies.txt |

### settings_ui.rs — вкладка «аккаунты и доступ»: QR-мост с телефоном

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.section.accounts.lan | мост с телефоном | phone bridge | settings_ui.rs:1277 — заголовок секции<br>lowercase, коротко<br>Секция LAN-моста ПК↔Android |
| settings.row.lan_receive.name | приём с телефона | receive from phone | settings_ui.rs:1282 — indexed_row — название<br>lowercase, коротко<br>Включение приёма ссылок с телефона по Wi-Fi |
| settings.row.lan_receive.keywords | телефон отправляет ссылки на этот пк по wi-fi. С чужих адресов работает только токен пары: без него (и расширениям с других машин) всё отклоняется. Переключение действует сразу, без перезапуска | your phone sends links to this pc over wi-fi. other addresses need the pairing token: without it (including browser extensions on other devices) requests are rejected. changes take effect immediately, no restart required | settings_ui.rs:1283 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка приёма с телефона |
| settings.badge.lan.paired | телефон спарен | paired | settings_ui.rs:1291 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Пара с телефоном уже установлена (токен есть) |
| settings.badge.lan.off | выключено | off | settings_ui.rs:1293 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Мост выключен или пара ещё не создана |
| settings.row.lan_token.name | токен пары | pairing token | settings_ui.rs:1321 — indexed_row — название<br>lowercase, коротко<br>Секретный токен пары ПК↔телефон |
| settings.row.lan_token.keywords | его знает только телефон, спаренный по qr. Сменится при следующем удачном паровании; в sync bundle не входит | only the paired phone knows the token, which it gets by scanning the qr code. it changes next time pairing succeeds; not included in the sync bundle | settings_ui.rs:1322 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка токена пары |
| settings.badge.lan.issued | выдан | issued | settings_ui.rs:1330 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Токен пары создан |
| settings.badge.lan.will_create | будет создан сам | auto-generated | settings_ui.rs:1332 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Токен появится автоматически при первой паре |
| settings.placeholder.lan_token | создаётся автоматически | generated automatically | settings_ui.rs:1339 — плейсхолдер поля токена<br>lowercase, без ограничений<br>Подсказка поля токена пары |
| settings.row.lan_pc_name.name | имя пк в qr | pc name in qr | settings_ui.rs:1347 — indexed_row — название<br>lowercase, коротко<br>Имя компьютера для подписи в паре |
| settings.row.lan_pc_name.keywords | как телефон подписывает этот компьютер | how this computer appears on your phone | settings_ui.rs:1348 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка имени ПК |
| settings.btn.lan_default_name | по умолчанию | use default | settings_ui.rs:1356 — кнопка<br>lowercase, коротко<br>Сбросить имя ПК на автоматическое |
| settings.row.lan_qr.name | qr для телефона | phone qr code | settings_ui.rs:1407 — indexed_row — название<br>lowercase, коротко<br>Блок QR-кода для пары с телефоном |
| settings.row.lan_qr.keywords | настройки телефона → «подключить пк» → навести камеру. Код живёт 2 минуты и сгорает после первой удачной пары | phone settings → «connect pc» → point your camera at the code. the code expires after 2 minutes and can only be used to pair once | settings_ui.rs:1408 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка: как просканировать QR |
| settings.badge.lan.one_time | одноразовый | single-use | settings_ui.rs:1411 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Код QR одноразовый |
| settings.dialog.lan_qr.timer | код ещё {} с — потом сам сменится | code expires in {} s — then refreshes automatically | settings_ui.rs:1440 — подпись под QR-матрицей<br>lowercase, без ограничений<br>Таймер жизни QR-кода пары |
| settings.dialog.lan_qr.no_ips | адрес пк не определился — телефон и пк в одной сети? | couldn't find this pc's address — are the phone and pc on the same network? | settings_ui.rs:1469 — подпись (диалог QR)<br>lowercase, без ограничений<br>Список LAN-адресов пуст — подсказка о сети |
| settings.btn.lan_new_code | новый код | new code | settings_ui.rs:1483 — кнопка<br>lowercase, коротко<br>Перегенерировать одноразовый QR-код |
| settings.btn.lan_copy_code | копировать код | copy code | settings_ui.rs:1487 — кнопка<br>lowercase, коротко<br>Копировать одноразовый код пары в буфер |
| settings.dialog.lan_qr.fail | не удалось построить qr | couldn't generate qr code | settings_ui.rs:2227 — подпись (ошибка отрисовки)<br>lowercase, без ограничений<br>QR-матрица не построилась (payload слишком длинный и т.п.) |

### settings_ui.rs — вкладка «аккаунты и доступ»: Soulseek, прокси, P2P, Torznab

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.row.soulseek.keywords | логин и пароль для поиска отдельных flac-треков; после смены данных перезапустите программу | username and password for finding individual flac tracks; restart the app after changing them | settings_ui.rs:1517 — HelpTip/ключевые слова строки «soulseek»<br>lowercase, без ограничений<br>Подсказка входа Soulseek (название строки — латиница «soulseek») |
| settings.badge.soulseek.filled | данные заданы | set | settings_ui.rs:1525 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Логин и пароль Soulseek заполнены |
| settings.btn.done | готово | done | settings_ui.rs:1533 — кнопка; appearance.rs:348 — бейдж песочницы («готово»)<br>lowercase, коротко<br>Завершить редактирование данных Soulseek; в песочнице — образец бейджа Ok |
| settings.placeholder.password | пароль | password | settings_ui.rs:1540 — плейсхолдер<br>lowercase, коротко<br>Поле пароля Soulseek |
| settings.placeholder.login | логин | username | settings_ui.rs:1545 — плейсхолдер<br>lowercase, коротко<br>Поле логина Soulseek |
| uikit.btn.clear | очистить | clear | ui_kit.rs:773 (иконка-кнопка очистки SearchBar/Omnibox — тултип); settings_ui.rs:1549 (кнопка очистки данных Soulseek)<br>lowercase, коротко<br>Кнопка очистки поля поиска и кнопка очистки логина/пароля Soulseek |
| settings.btn.edit | изменить | edit | settings_ui.rs:1553 — кнопка<br>lowercase, коротко<br>Открыть редактирование логина/пароля Soulseek |
| settings.row.proxy_mode.name | прокси для сервисов | service proxy | settings_ui.rs:1566 — indexed_row — название<br>lowercase, коротко<br>Режим прокси для стриминговых сервисов |
| settings.row.proxy_mode.keywords | «авто по доменам»: youtube и стриминги с бот-защитой идут через прокси, soulseek-пиеры и российские сервисы (яндекс, vk, звук, hitmoz) — напрямую. «весь трафик» — через прокси всё, «напрямую» — прокси не используется | «by domain»: youtube and streaming services with bot protection use the proxy, soulseek peers and russian services (yandex, vk, zvuk, hitmoz) — connect directly. «all traffic» — proxy everything, «direct» — no proxy | settings_ui.rs:1567 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка режимов прокси |
| settings.opt.proxy.auto | авто по доменам | by domain | settings_ui.rs:1574 — опция сегмента<br>lowercase, ≤1–2 коротких слова<br>Выборочный прокси по доменам |
| settings.opt.proxy.global | весь трафик | all traffic | settings_ui.rs:1575 — опция сегмента<br>lowercase, ≤1–2 коротких слова<br>Глобальный режим прокси |
| settings.opt.direct | напрямую | direct | settings_ui.rs:1576 (опция «прокси для сервисов»), 1598 (бейдж «p2p через socks5»)<br>lowercase, ≤1–2 коротких слова<br>Без прокси; то же слово — бейдж у P2P |
| settings.row.p2p_socks.name | p2p через socks5 | p2p over socks5 | settings_ui.rs:1587 — indexed_row — название<br>lowercase, коротко<br>SOCKS5-прокси для P2P-трафика |
| settings.row.p2p_socks.keywords | прокси для P2P-трафика (Soulseek + BitTorrent): обходит резку peer-протокола провайдером. Пусто — найти локальный прокси автоматически (v2rayN, Clash, Nekoray…); можно задать свой адрес вида 127.0.0.1:10808. Применяется после перезапуска | proxy for p2p traffic (soulseek + bittorrent): keeps your isp from blocking peer traffic. leave blank — find a local proxy automatically (v2rayn, clash, nekoray…); or enter an address like 127.0.0.1:10808. takes effect after a restart | settings_ui.rs:1588 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка P2P-прокси |
| settings.badge.filled | задан | set | settings_ui.rs:1596 (p2p socks), 1631 (torznab url), 1719 (deezer arl), 1803 (звук токен) — бейджи<br>lowercase, ≤1–2 коротких слова<br>Значение поля заполнено |
| settings.row.torznab.keywords | адреса api индексаторов (prowlarr / jackett) для поиска flac на приватных трекерах; несколько — через запятую или с новой строки. переменная окружения vgd_torznab_url переопределяет поле | indexer api endpoints (prowlarr / jackett) for finding flac on private trackers; for multiple addresses — use commas or newlines. the vgd_torznab_url environment variable overrides this field | settings_ui.rs:1621 — HelpTip/ключевые слова строки «torznab url»<br>lowercase, без ограничений<br>Подсказка адресов Torznab-индексаторов |
| settings.badge.torznab.env | задан в env | from env | settings_ui.rs:1629 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Адрес переопределён переменной окружения |
| settings.badge.empty | не задан | not set | settings_ui.rs:1633 (torznab url), 1721 (deezer arl), 1805 (звук токен) — бейджи<br>lowercase, ≤1–2 коротких слова<br>Значение поля пусто |
| settings.btn.check | проверить | check | settings_ui.rs:1637 — кнопка<br>lowercase, коротко<br>Проверка капабилити Torznab (t=caps) |
| settings.status.torznab.no_url | torznab: адрес не задан | torznab: no address set | settings_ui.rs:1644 — тост/статус<br>lowercase, без ограничений<br>Проверка Torznab без адреса |
| settings.status.torznab.checking | torznab: проверяю… | torznab: checking… | settings_ui.rs:1647 — тост/статус<br>lowercase, без ограничений<br>Проверка Torznab в процессе |
| settings.status.torznab.ok | torznab: {text} | torznab: {text} | settings_ui.rs:1652 — тост/статус<br>lowercase, без ограничений<br>Результат проверки Torznab |
| settings.status.torznab.error | torznab: {e} | torznab: {e} | settings_ui.rs:1653 — тост/статус<br>lowercase, без ограничений<br>Ошибка проверки Torznab |
| settings.row.torznab_key.keywords | общий apikey для всех адресов; пусто — если ключ уже внутри адреса. переменная окружения vgd_torznab_key переопределяет поле | one apikey for all endpoints; leave blank — if the key is already in the url. the vgd_torznab_key environment variable overrides this field | settings_ui.rs:1678 — HelpTip/ключевые слова строки «torznab api key»<br>lowercase, без ограничений<br>Подсказка общего ключа Torznab |
| settings.row.dht_fallback.keywords | если трекеры и p2p-индексаторы ничего не нашли — тихий поиск по dht-индексу bitsearch (4 секунды на запрос, любая ошибка — пусто). медленнее и ненадёжнее, по умолчанию выключен | if trackers and p2p indexers don't find a match — try the bitsearch dht index in the background (4 seconds per request, fail quietly — no results on error). slower and less reliable, off by default | settings_ui.rs:1698 — HelpTip/ключевые слова строки «dht-fallback (bitsearch)»<br>lowercase, без ограничений<br>Подсказка DHT-фолбэка |

### settings_ui.rs — вкладка «аккаунты и доступ»: Deezer, Netease, Khinsider, Звук

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.row.deezer.keywords | токен своего аккаунта: с ним Deezer отдаёт flac; без него — общедоступные токены, обычно mp3 320. Проверяется при первом скачивании, перезапуск не нужен | your account token: deezer serves flac with it; without one — public tokens are used, usually mp3 320. checked on the first download, no restart needed | settings_ui.rs:1711 — HelpTip/ключевые слова строки «deezer (arl)»<br>lowercase, без ограничений<br>Подсказка ARL-токена Deezer |
| settings.row.netease.keywords | необязательная vip-cookie netease cloud music: резерв после пула публичных шлюзов — с ней netease отдаёт flac, который шлюзы недодали. Взять: music.163.com → войти → f12 → application → cookies → music_u | optional vip cookie for netease cloud music: fallback after the public gateway pool — netease may provide flac, even when the gateways don't. to get it: music.163.com → sign in → f12 → application → cookies → music_u | settings_ui.rs:1740 — HelpTip/ключевые слова строки «netease (music_u)»<br>lowercase, без ограничений<br>Подсказка cookie music_u |
| settings.badge.filled_f | задана | set | settings_ui.rs:1748 — бейдж (netease music_u)<br>lowercase, ≤1–2 коротких слова<br>Cookie задана (женский род) |
| settings.badge.empty_f | не задана | not set | settings_ui.rs:1750 — бейдж (netease music_u)<br>lowercase, ≤1–2 коротких слова<br>Cookie пуста |
| settings.badge.khinsider.ready | активен | active | settings_ui.rs:1767 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Проверка Cloudflare khinsider пройдена |
| settings.badge.need_update | нужно обновить | update needed | settings_ui.rs:1768 (khinsider), 2040 (приложение spotify) — бейджи<br>lowercase, ≤1–2 коротких слова<br>Проверка истекла / аддон spicetify отличается от встроенного |
| settings.badge.khinsider.not_passed | не пройден | unverified | settings_ui.rs:1769 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Проверка Cloudflare не пройдена |
| settings.row.khinsider.keywords | осты игр с khinsider.com: flac в lossless и mp3 в lossy; сайт за cloudflare — раз в пару недель подтверждайте проверку | game soundtracks from khinsider.com: flac under lossless and mp3 under lossy; the site uses cloudflare — redo the check every couple of weeks | settings_ui.rs:1774 — HelpTip/ключевые слова строки «khinsider (cloudflare)»<br>lowercase, без ограничений<br>Подсказка источника саундтреков khinsider |
| settings.btn.khinsider.check | пройти проверку | verify | settings_ui.rs:1777 — кнопка<br>lowercase, коротко<br>Открыть браузер для проверки Cloudflare |
| settings.status.khinsider.error | khinsider: {error} | khinsider: {error} | settings_ui.rs:1783 — тост/статус<br>lowercase, без ограничений<br>Ошибка открытия проверки khinsider |
| settings.row.zvuk.keywords | x-auth-token своего аккаунта: без него источник «звук» пропускается, с ним — прямой flac без drm и свои плейлисты по ссылке. Взять: zvuk.com → войти → f12 → network → любой запрос → заголовок x-auth-token | your account's x-auth-token: without it the «zvuk» source is skipped, with it — download flac without drm and access your playlist links. to get it: zvuk.com → sign in → f12 → network → any request → x-auth-token header | settings_ui.rs:1795 — HelpTip/ключевые слова строки «звук (токен)»<br>lowercase, без ограничений<br>Подсказка токена «Звука» |

### settings_ui.rs — вкладка «вид и обновления»: интеграции (расширение браузера, Spotify)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.section.integrations | интеграции | integrations | settings_ui.rs:1820 — заголовок секции<br>lowercase, коротко<br>Секция расширений и интеграций |
| settings.caption.ext.no_browsers | поддерживаемые браузеры не найдены — установите расширение вручную | no supported browsers found — install the extension manually | settings_ui.rs:1840 — подпись (caption)<br>lowercase, без ограничений<br>Ни один браузер не найден: показываются кнопки ручной установки |
| settings.btn.ext.page_url | адрес страницы | page address | settings_ui.rs:1843 — кнопка<br>lowercase, коротко<br>Копирует адрес chrome://extensions/ в буфер |
| settings.hint.ext.page_url | копирует адрес страницы расширений (chrome://extensions/) в буфер обмена | copies the extensions page address (chrome://extensions/) to the clipboard | settings_ui.rs:1846 — тултип кнопки<br>lowercase, без ограничений<br>Hover-подсказка кнопки «адрес страницы» |
| settings.status.ext.page_url | адрес страницы расширений скопирован — вставьте его в адресную строку браузера, включите «режим разработчика» и перетащите папку extension (путь — кнопкой «папка») | extensions page address copied — paste it into your browser's address bar, turn on «developer mode» and drag in the extension folder (for its path — click «folder») | settings_ui.rs:1853 — тост/статус<br>lowercase, без ограничений<br>Итог копирования адреса страницы расширений |
| settings.status.ext.marker.manual | браузер не найден (вручную) | browser not found (manual install) | settings_ui.rs:1854 — маркер состояния ext_steps (не отображается напрямую; в :1973 сравнение name.contains("(вручную)"))<br>lowercase, без ограничений<br>Селектор варианта инструкции установки |
| settings.btn.ext.folder | папка | folder | settings_ui.rs:1856, 1891 — кнопка<br>lowercase, коротко<br>Копирует путь к папке extension |
| settings.hint.ext.folder | копирует путь к папке extension в буфер обмена | copies the extension folder path to the clipboard | settings_ui.rs:1858, 1893 — тултип кнопки<br>lowercase, без ограничений<br>Hover-подсказка кнопки «папка» |
| settings.btn.browser.yandex | яндекс | yandex | settings_ui.rs:1873 — кнопка установки в Яндекс.Браузер<br>lowercase, коротко<br>Кнопка установки расширения в Яндекс.Браузер (остальные — chrome, brave, edge, firefox: латиница) |
| settings.hint.ext.install_browser | установить расширение: скопирует адрес {page} — вставьте его в адресную строку браузера | install the extension: copies {page} — paste it into your browser's address bar | settings_ui.rs:1882 — тултип кнопок браузеров<br>lowercase, без ограничений<br>Hover-подсказка при установке расширения в конкретный браузер |
| settings.status.ext.folder_copied | путь папки extension скопирован — вставьте его в адресную строку Проводника или перетащите папку на страницу расширений | extension folder path copied — paste it into file explorer's address bar or drag the folder onto the extensions page | settings_ui.rs:1907 — тост/статус<br>lowercase, без ограничений<br>Итог копирования пути папки расширения |
| settings.wizard.ext.title | поставьте расширение — на сайтах появятся кнопки ↓ | install the extension — get ↓ buttons on supported sites | settings_ui.rs:1924 — мастер первого запуска (заголовок)<br>lowercase, без ограничений<br>Предложение установить расширение до появления строки в настройках |
| settings.btn.later | позже | later | settings_ui.rs:1929 (мастер расширения); update_ui.rs:427, 431 (плашка обновления — иконка и пилюля) — кнопка/пилюля<br>lowercase, коротко<br>Отложить действие (установка расширения / плашка обновления) |
| settings.row.extension.keywords | кнопки ↓ на youtube, spotify, soundcloud, яндекс музыке, apple music, vk и других сайтах; установка в chrome, edge, яндекс браузер и firefox | ↓ buttons on youtube, spotify, soundcloud, yandex music, apple music, vk and other sites; works in chrome, edge, yandex browser and firefox | settings_ui.rs:1945 — HelpTip/ключевые слова строки «расширение браузера»<br>lowercase, без ограничений<br>Подсказка строки расширения |
| settings.badge.ext.connected | подключено | connected | settings_ui.rs:1953 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Расширение обнаружено |
| settings.badge.ext.not_connected | не подключено | disconnected | settings_ui.rs:1955 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Расширение не установлено |
| settings.dialog.ext_steps.firefox.1 | 1. подтвердите «добавить» в firefox; | 1. choose «add» in firefox; | settings_ui.rs:1976 — шаг инструкции (firefox)<br>lowercase, без ограничений<br>Первый шаг установки в Firefox |
| settings.dialog.ext_steps.firefox.2 | 2. разрешите доступ к сайтам; | 2. allow access to sites; | settings_ui.rs:1977 — шаг инструкции (firefox)<br>lowercase, без ограничений<br>Второй шаг установки в Firefox |
| settings.dialog.ext_steps.firefox.3 | 3. при первом запуске разрешите открытие ссылок vgd://. | 3. allow vgd:// links to open the first time you're asked. | settings_ui.rs:1978 — шаг инструкции (firefox)<br>lowercase, без ограничений<br>Третий шаг установки в Firefox |
| settings.dialog.ext_steps.manual.1 | 1. вставьте скопированный адрес (chrome://extensions/) в адресную строку браузера; | 1. paste the copied address (chrome://extensions/) into your browser's address bar; | settings_ui.rs:1982 — шаг инструкции (вручную)<br>lowercase, без ограничений<br>Первый шаг ручной установки |
| settings.dialog.ext_steps.manual.2 | 2. включите «режим разработчика»; | 2. turn on «developer mode»; | settings_ui.rs:1983, 1989 — шаг инструкции (вручную и chromium)<br>lowercase, без ограничений<br>Второй шаг установки |
| settings.dialog.ext_steps.manual.3 | 3. нажмите «папка» выше и перетащите папку extension на страницу расширений. | 3. click «folder» above and drag the extension folder onto the extensions page. | settings_ui.rs:1984 — шаг инструкции (вручную)<br>lowercase, без ограничений<br>Третий шаг ручной установки |
| settings.dialog.ext_steps.chromium.1 | 1. вставьте скопированный адрес в адресную строку браузера (chromium не открывает chrome:// извне); | 1. paste the copied address into your browser's address bar (chromium won't open chrome:// links from other apps); | settings_ui.rs:1988 — шаг инструкции (chromium)<br>lowercase, без ограничений<br>Первый шаг установки в chromium-браузер |
| settings.dialog.ext_steps.chromium.3 | 3. нажмите «папка» выше и перетащите папку extension на страницу расширений (если расширение уже было — обновите его). | 3. click «folder» above and drag the extension folder onto the extensions page (if it's already installed — update it). | settings_ui.rs:1990 — шаг инструкции (chromium)<br>lowercase, без ограничений<br>Третий шаг установки в chromium-браузер |
| settings.dialog.ext_steps.manual.title | установка расширения вручную | manual extension install | settings_ui.rs:1994 — заголовок инструкции<br>lowercase, без ограничений<br>Заголовок блока шагов при ручной установке |
| settings.dialog.ext_steps.browser.title | установка в {name} | install in {name} | settings_ui.rs:1996 — заголовок инструкции<br>lowercase, без ограничений<br>Заголовок блока шагов: «установка в firefox» и т.п. |
| settings.btn.got_it | понятно, скрыть | ok, hide | settings_ui.rs:2005 — кнопка<br>lowercase, коротко<br>Скрыть блок шагов установки |
| settings.badge.spotify.ok | актуально | current | settings_ui.rs:2039 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Аддон vgd.js совпадает со встроенным |
| settings.badge.spotify.not_installed | не установлено | not installed | settings_ui.rs:2042 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Spicetify/кнопки не установлены |
| settings.badge.spotify.no_spotify | spotify не найден | spotify missing | settings_ui.rs:2048 — бейдж<br>lowercase, ≤1–2 коротких слова<br>Приложение Spotify не обнаружено |
| settings.badge.spotify.store | microsoft store не поддерживается | store unsupported | settings_ui.rs:2054 — бейдж<br>lowercase, ≤1–2 коротких слова (длиннее обычного — допустимо для ошибки)<br>Версия Spotify из MS Store не поддерживается |
| settings.btn.spotify.reinstall | переустановить | reinstall | settings_ui.rs:2039 — кнопка (primary)<br>lowercase, коротко<br>Свежий vgd.js + spicetify apply |
| settings.btn.install | установить | install | settings_ui.rs:2044, 2050, 2056 — кнопка (spotify)<br>lowercase, коротко<br>Установка spicetify-кнопок / spicetify |
| settings.btn.spotify.unfollow | не следить | stop monitoring | settings_ui.rs:2066 — кнопка<br>lowercase, коротко<br>Отключить автопочинку кнопок Spotify |
| settings.row.spotify.keywords | кнопки скачивания в интерфейсе spotify через spicetify: аддон vgd.js сверяется со встроенным в программу и обновляется без переустановки всего spicetify; после обновления spotify кнопки возвращаются сами | download buttons in spotify via spicetify: vgd.js is checked against the bundled add-on and updated without reinstalling spicetify; the buttons come back automatically after spotify updates | settings_ui.rs:2063 — HelpTip/ключевые слова строки «приложение spotify»<br>lowercase, без ограничений<br>Подсказка строки Spotify |
| settings.status.spicetify.updating | обновляю аддон spicetify… | updating the spicetify add-on… | settings_ui.rs:2079 — тост/статус<br>lowercase, без ограничений<br>Обновление аддона в процессе |
| settings.status.spicetify.updated | аддон spicetify обновлён | spicetify add-on updated | settings_ui.rs:2086 — тост/статус<br>lowercase, без ограничений<br>Аддон обновлён |
| settings.status.spicetify.error | spicetify: {error} | spicetify: {error} | settings_ui.rs:2087 — тост/статус<br>lowercase, без ограничений<br>Ошибка обновления аддона |
| settings.status.spotify.installing | ставлю кнопки в spotify (spotify перезапустится)… | installing download buttons in spotify (spotify will restart)… | settings_ui.rs:2093 — тост/статус<br>lowercase, без ограничений<br>Полная установка кнопок Spotify |

### settings_ui.rs — вкладка «аккаунты и доступ»: витрины и вкладка «вид и обновления»: масштаб

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.section.lists_only | витрины только со списками треков | tracklist-only services | settings_ui.rs:2112 — заголовок секции<br>lowercase, коротко<br>Секция сервисов, отдающих только списки треков |
| settings.btn.show_services | показать список сервисов | show services | settings_ui.rs:2119 — Disclosure (раскрывающийся блок)<br>lowercase, коротко<br>Раскрыть список витрин-сервисов |
| settings.badge.lists.via_browser | через браузер | in browser | settings_ui.rs:2143 — бейдж (витрины)<br>lowercase, ≤1–2 коротких слова<br>Витрина работает через расширение |
| settings.section.ui_scale | масштаб интерфейса | ui scale | settings_ui.rs:2164 — заголовок секции<br>lowercase, коротко<br>Секция масштаба интерфейса |
| settings.row.ui_scale.name | масштаб | scale | settings_ui.rs:2168 — indexed_row — название<br>lowercase, коротко<br>Сегмент 80–150% масштаба |
| settings.row.ui_scale.keywords | размер интерфейса в обычном окне | interface size in a regular window | settings_ui.rs:2169 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка масштаба |
| settings.row.ui_scale_auto.name | подстраивать масштаб под окно | scale to window size | settings_ui.rs:2186 — indexed_row — название<br>lowercase, коротко<br>Автомасштаб по ширине окна |
| settings.row.ui_scale_auto.keywords | узкое окно — мельче, развёрнутое — крупнее; выключено — фиксированный масштаб | narrow window — smaller ui, maximized window — larger ui; off — fixed scale | settings_ui.rs:2187 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка автомасштаба |
| settings.section.appearance | оформление | appearance | settings_ui.rs:2194 — заголовок секции<br>lowercase, коротко<br>Секция тем оформления (содержимое — appearance.rs) |
| settings.section.updates | обновления | updates | settings_ui.rs:2197 — заголовок секции<br>lowercase, коротко<br>Секция обновлений yt-dlp и программы |
| settings.row.ytdlp.keywords | если видео перестали скачиваться, обновите yt-dlp | if videos stop downloading, update yt-dlp | settings_ui.rs:2203 — HelpTip/ключевые слова строки «yt-dlp {версия}»<br>lowercase, без ограничений<br>Подсказка строки версии yt-dlp (название строки динамическое) |

### update_ui.rs — обновление программы

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| update.unit.mb | {значение} МБ | {значение} mb | update_ui.rs:97 — функция mb() (формат "{:.0} МБ")<br>lowercase, без ограничений<br>Единица размера файла в плашке обновления |
| update.notes.empty | описания нет — подробности на странице релиза. | no release notes — see the release page for details. | update_ui.rs:119 — текст окна «что нового»<br>lowercase, без ограничений<br>У релиза пустое описание |
| update.log.updated | Программа обновлена: {from} → {to} | app updated: {from} → {to} | update_ui.rs:135 — журнал<br>lowercase, без ограничений (в оригинале — с заглавной «П»)<br>Запись журнала после успешного обновления |
| update.status.updated | обновлено до версии {to} | updated to {to} | update_ui.rs:136 — тост/статус<br>lowercase, без ограничений<br>Статусная строка после обновления |
| update.log.install_failed | Ошибка: обновление до {to} не установилось. Журнал {}:\n{log} | error: update to {to} failed to install. log {}:\n{log} | update_ui.rs:140 — журнал<br>lowercase, без ограничений (в оригинале — с заглавной «О»)<br>Неудачная установка обновления, путь журнала |
| update.status.install_failed | версия {to} не установилась — подробности в журнале | version {to} didn't install — see the log for details | update_ui.rs:145 — бейдж/фаза Failed (статус)<br>lowercase, без ограничений<br>Причина ошибки в плашке обновления |
| update.status.checking | проверяю… | checking… | update_ui.rs:166, 626 — статус/кнопка (в :626 — надпись кнопки «проверить обновления» во время проверки)<br>lowercase, ≤1–2 коротких слова<br>Проверка обновления в процессе |
| update.status.available | доступна версия {} | version {} available | update_ui.rs:192 (итог проверки в настройках), 409 (плашка на главной)<br>lowercase, без ограничений<br>Найдена новая версия |
| update.log.available | Доступна новая версия: {} (сейчас {APP_VERSION}) | new version available: {} (current version {APP_VERSION}) | update_ui.rs:199 — журнал<br>lowercase, без ограничений (в оригинале — с заглавной «Д»)<br>Запись журнала о найденной версии |
| update.status.latest | установлена последняя версия | up to date | update_ui.rs:206 — статус (итог ручной проверки)<br>lowercase, без ограничений<br>Обновлений нет |
| update.status.check_failed | не удалось проверить: {e} | couldn't check for updates: {e} | update_ui.rs:217 — статус (ручная проверка)<br>lowercase, без ограничений<br>Ошибка проверки обновлений |
| update.log.check_failed | Проверка обновлений: {e} | update check: {e} | update_ui.rs:219 — журнал (фоновая проверка)<br>lowercase, без ограничений (в оригинале — с заглавной «П»)<br>Ошибка фоновой проверки |
| update.log.downloaded_ok | Обновление {} скачано, контрольная сумма совпала | update {} downloaded, checksum verified | update_ui.rs:240 — журнал<br>lowercase, без ограничений (в оригинале — с заглавной «О»)<br>Скачивание прошло, sha-256 совпал |
| update.cmp.cancelled | отменено | canceled | update_ui.rs:248 — сравнение Err(e) == "отменено"<br>lowercase, ≤1–2 коротких слова<br>Строка-маркер отмены из vgd::update; совпадает с текстом ошибки отмены скачивания |
| update.log.download_error | Ошибка: обновление {}: {e} | error: update {}: {e} | update_ui.rs:250 — журнал<br>lowercase, без ограничений (в оригинале — с заглавной «О»)<br>Ошибка скачивания/подготовки обновления |
| update.toast.title | Доступна версия {} | version {} available | update_ui.rs:276 — уведомление Windows (заголовок)<br>с заглавной «Д» (системное уведомление)<br>Toast Windows о новой версии |
| update.toast.body | {APP_NAME} {APP_VERSION} → {}. Откройте окно программы, чтобы обновить. | {APP_NAME} {APP_VERSION} → {}. to update, open the app window. | update_ui.rs:278 — уведомление Windows (текст)<br>с заглавной «О» (системное уведомление)<br>Тело toast-уведомления об обновлении |
| update.log.downloading | Скачиваю обновление {}: {} | downloading update {}: {} | update_ui.rs:318 — журнал<br>lowercase, без ограничений (в оригинале — с заглавной «С»)<br>Начало скачивания обновления |
| update.log.installing | Устанавливаю обновление {} — программа перезапустится | installing update {} — the app will restart | update_ui.rs:348 — журнал<br>lowercase, без ограничений (в оригинале — с заглавной «У»)<br>Запуск установки обновления |
| update.log.error | Ошибка: {e} | error: {e} | update_ui.rs:358 — журнал<br>lowercase, без ограничений (в оригинале — с заглавной «О»)<br>Ошибка запуска установки |
| update.banner.link.hide | скрыть | hide | update_ui.rs:417 (тогл «что нового»), 553 (иконка закрытия плашки ошибки) — ссылка/тултип иконки<br>lowercase, коротко<br>Скрыть список изменений / плашку ошибки |
| update.banner.link.whats_new | что нового | what's new | update_ui.rs:419 — ссылка в плашке<br>lowercase, коротко<br>Показать release notes |
| update.banner.btn.update | обновить | update | update_ui.rs:435 (плашка), 644 (строка в настройках); settings_ui.rs:2040 (spotify), 2206 (yt-dlp) — кнопка/пилюля/ссылка<br>lowercase, коротко<br>Начать обновление (в настройках — установка кнопок Spotify или yt-dlp) |
| update.banner.link.release_page | страница релиза | release page | update_ui.rs:460 — ссылка<br>lowercase, коротко<br>Открыть страницу релиза на GitHub |
| update.banner.link.skip_version | пропустить эту версию | skip version | update_ui.rs:465 — ссылка<br>lowercase, коротко<br>Пропустить конкретную версию |
| update.banner.downloading | скачиваю версию {} — {pct:.0}% ({} из {}) | downloading version {} — {pct:.0}% ({} of {}) | update_ui.rs:483 — плашка (прогресс)<br>lowercase, без ограничений<br>Прогресс скачивания обновления |
| update.banner.btn.cancel | отменить | cancel | update_ui.rs:492 (фаза скачивания), 519 (фаза готовности) — пилюля<br>lowercase, коротко<br>Отменить обновление |
| update.banner.ready | версия {} скачана — установится, когда закончатся загрузки | version {} downloaded — ready to install, as soon as the current downloads finish | update_ui.rs:512 — плашка<br>lowercase, без ограничений<br>Обновление ждёт окончания загрузок |
| update.banner.btn.update_now | обновить сейчас | update now | update_ui.rs:523 — пилюля<br>lowercase, коротко<br>Установить немедленно |
| update.banner.hover.interrupt | загрузки прервутся и докачаются после перезапуска | downloads pause and resume after restart | update_ui.rs:525 — тултип «обновить сейчас»<br>lowercase, без ограничений<br>Предупреждение о прерывании загрузок |
| update.banner.installing | устанавливаю версию {} — программа перезапустится… | installing version {} — the app will restart… | update_ui.rs:538 — плашка<br>lowercase, без ограничений<br>Установка идёт |
| update.banner.failed | не удалось обновить: {err} | couldn't update: {err} | update_ui.rs:548 — плашка (ошибка)<br>lowercase, без ограничений<br>Ошибка обновления в плашке |
| update.banner.btn.retry | повторить | retry | update_ui.rs:557 — пилюля<br>lowercase, коротко<br>Повторить обновление после ошибки |
| update.dialog.ask.title | обновление до {} | update to {} | update_ui.rs:582 — модальный диалог (заголовок)<br>lowercase, коротко<br>Диалог «идут загрузки» |
| update.dialog.ask.body | сейчас идут загрузки. обновление скачается сразу, а установится, когда они закончатся. можно и сейчас — прерванное докачается после перезапуска. | downloads are in progress. the update downloads now, then installs later, once they finish. you can install now — interrupted downloads resume after restart. | update_ui.rs:586 — модальный диалог (текст)<br>lowercase, без ограничений<br>Пояснение выбора времени установки |
| update.dialog.ask.btn.after | после загрузок | after downloads | update_ui.rs:594 — кнопка<br>lowercase, ≤1–2 коротких слова<br>Установить, когда загрузки закончатся |
| update.dialog.ask.btn.now | сейчас | now | update_ui.rs:599 — кнопка<br>lowercase, коротко<br>Установить немедленно |
| update.dialog.ask.btn.cancel | отмена | cancel | update_ui.rs:604 — кнопка<br>lowercase, коротко<br>Закрыть диалог без действия |
| update.tip.windows_setup | установленная версия: обновление ставится установщиком, тихо, без вопросов. | installed version: updates run through the installer, in the background, with no prompts. | update_ui.rs:615 — HelpTip (вариант setup)<br>lowercase, без ограничений<br>Описание обновления установленной версии |
| update.tip.portable | версия без установки (portable): новые файлы распаковываются и заменяют старые после выхода программы. | standalone version (portable): new files are unpacked and replace the old ones after the app exits. | update_ui.rs:616 — HelpTip (вариант portable)<br>lowercase, без ограничений<br>Описание обновления portable-версии |
| update.row.selfupdate.keywords | {kind} программа скачивает обновление с github ({}), проверяет контрольную сумму sha-256 и перезапускается. настройки и очередь сохраняются. | {kind} the app downloads the update from github ({}), verifies the sha-256 checksum and restarts. your settings and queue are kept. | update_ui.rs:619 — HelpTip строки «{APP_NAME} {APP_VERSION}»<br>lowercase, без ограничений<br>Общая подсказка строки самопроверки обновления |
| update.row.selfupdate.btn.check | проверить обновления | check updates | update_ui.rs:628 — кнопка<br>lowercase, коротко<br>Ручная проверка обновлений |
| update.row.auto.name | проверять обновления автоматически | check for updates automatically | update_ui.rs:653 — indexed_row — название<br>lowercase, коротко<br>Автопроверка обновлений |
| update.row.auto.keywords | при запуске программы, не чаще раза в 6 часов. найдётся новая версия — на главной появится плашка, а если окно спрятано в трей — уведомление windows. | at startup, no more than once every 6 hours. if there's an update — look for a banner on the main screen, or if the app is in the tray — a windows notification. | update_ui.rs:653 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка автопроверки |
| update.row.beta.name | бета-версии | beta releases | update_ui.rs:659 — indexed_row — название<br>lowercase, коротко<br>Переключатель pre-release версий |
| update.row.beta.keywords | предлагать и предварительные версии (pre-release на github): новое раньше, но возможны ошибки. | include preview builds (pre-release on github): get new features sooner, with a higher chance of bugs. | update_ui.rs:659 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка бета-версий |

### appearance.rs — оформление: выбор и редактор тем

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.theme.status.file_changed | файл темы изменён — применено | theme file changed — applied | appearance.rs:99 — тост/статус<br>lowercase, без ограничений<br>Файл своей темы изменён снаружи, перечитан и применён |
| settings.theme.row.builtin.name | тема | theme | appearance.rs:137 — row (название строки)<br>lowercase, коротко<br>Выбор встроенной/своей темы (ComboBox) |
| settings.theme.row.builtin.keywords | встроенные темы не меняются. своя тема — файл в папке тем: им можно поделиться (кнопка «экспорт») или взять чужой («импорт»). | built-in themes can't be edited. a custom theme — a file in the themes folder: share yours (click «export») or add someone else's (click «import»). | appearance.rs:137 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка выбора темы |
| settings.theme.row.custom.name | свои темы | custom themes | appearance.rs:168 — row (название строки)<br>lowercase, коротко<br>Управление своими темами |
| settings.theme.row.custom.keywords | «создать» — копия текущей темы: в ней можно менять цвета, скругление, шрифт и значки. раскладка (навигация сверху/снизу, вид карточек и кнопок, фон-градиент, размер шрифта) задаётся в файле темы — в папке тем лежит пример со всеми полями и пояснениями. «импорт» — добавить тему из файла .json. | «create» — copies the active theme: change its colors, corner radius, font and icons. layout (top/bottom navigation, card and button style, background gradient, font size) is defined in the theme file — the themes folder has an annotated example with every field. «import» — add a theme from a .json file. | appearance.rs:168 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка редактора своих тем |
| settings.theme.btn.folder | папка тем | themes folder | appearance.rs:169 — кнопка<br>lowercase, коротко<br>Открыть папку тем в Проводнике |
| settings.theme.status.guide_error | не записать инструкцию: {e} | couldn't write the guide: {e} | appearance.rs:173 — тост/статус<br>lowercase, без ограничений<br>Не удалось записать инструкцию по темам |
| settings.theme.btn.import | импорт… | import… | appearance.rs:178 — кнопка<br>lowercase, коротко<br>Импорт темы из .json |
| settings.theme.filter | тема | theme | appearance.rs:179, 492 — фильтр диалога выбора файла (rfd add_filter)<br>lowercase, коротко<br>Фильтр файлов «.json» в диалоге импорта/экспорта |
| settings.theme.status.added | тема «{}» добавлена | theme «{}» added | appearance.rs:182 — тост/статус<br>lowercase, без ограничений<br>Тема успешно импортирована |
| settings.theme.btn.create | создать | create | appearance.rs:189 — кнопка<br>lowercase, коротко<br>Создать копию текущей темы |
| settings.theme.new_copy_name | моя {} / {} копия | my {} / {} copy | appearance.rs:191 — автоимя новой темы (format!("моя {}", name) / format!("{} копия", name))<br>lowercase, без ограничений<br>Название создаваемой копии темы |
| settings.theme.btn.delete_confirm | точно удалить? | delete? | appearance.rs:196 — кнопка (второй шаг подтверждения)<br>lowercase, ≤1–2 коротких слова<br>Подтверждение удаления своей темы |
| settings.theme.hint.errors | исправьте файл и нажмите на список тем — он перечитается. как читать ошибку — в «КАК СДЕЛАТЬ ТЕМУ.html» в папке тем. | fix the file and click the theme list — it will reload. for help reading errors — see «КАК СДЕЛАТЬ ТЕМУ.html» in the themes folder. | appearance.rs:213 — hint<br>lowercase, без ограничений<br>Подсказка при ошибках чтения файлов тем |
| settings.theme.row.name | название | name | appearance.rs:406 — row (название строки)<br>lowercase, коротко<br>Переименование своей темы |
| settings.theme.row.corners.name | скругление углов | corner radius | appearance.rs:421 — row (название строки)<br>lowercase, коротко<br>Ползунок радиуса скругления |
| settings.theme.row.corners.keywords | 0 — квадратные углы, 1 — как в тёмной теме, 3 — совсем круглые. | 0 — square corners, 1 — like the dark theme, 3 — fully rounded. | appearance.rs:422 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка ползунка скругления |
| settings.theme.row.font | шрифт | font | appearance.rs:436 — row (название строки)<br>lowercase, коротко<br>Сегмент выбора шрифта (набор FONTS из vgd::theme) |
| settings.theme.row.icons.name | значки | icons | appearance.rs:448 — row (название строки)<br>lowercase, коротко<br>Сегмент выбора набора значков |
| settings.theme.row.icons.keywords | «тонкие» — значки windows (segoe mdl2), «символы» — обычные знаки ↓ ⚙ ☰ ✕. | «thin» — windows icons (segoe mdl2), «symbols» — plain characters ↓ ⚙ ☰ ✕. | appearance.rs:449 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка наборов значков |
| settings.theme.colors_hint | цвета — щелчок по квадратику открывает пипетку | colors — click a swatch to open the color picker | appearance.rs:463 — подпись над палитрой<br>lowercase, без ограничений<br>Пояснение редактора цветов темы |
| settings.theme.row.file.name | файл темы | theme file | appearance.rs:488 — row (название строки)<br>lowercase, коротко<br>Экспорт темы в файл |
| settings.theme.row.file.keywords | одна тема — один файл .json: его можно отправить другу, а он добавит его кнопкой «импорт». | one theme — one .json file: send it to a friend, who can add it with «import». | appearance.rs:488 — HelpTip/ключевые слова<br>lowercase, без ограничений<br>Подсказка экспорта темы |
| settings.theme.btn.export | экспорт… | export… | appearance.rs:489 — кнопка<br>lowercase, коротко<br>Сохранить тему в .json |
| settings.theme.status.saved | сохранено: {} | saved: {} | appearance.rs:497 — тост/статус<br>lowercase, без ограничений<br>Тема сохранена по пути {} |
| settings.theme.status.deleted | тема «{}» удалена | theme «{}» deleted | appearance.rs:550 — тост/статус<br>lowercase, без ограничений<br>Своя тема удалена |
| settings.theme.status.delete_error | не удалить {}: {e} | couldn't delete {}: {e} | appearance.rs:554 — тост/статус<br>lowercase, без ограничений<br>Не удалось удалить файл темы |

### appearance.rs — песочница компонентов (preview ui_kit)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| settings.theme.sandbox.toggle | показать песочницу компонентов | show component sandbox | appearance.rs:221 — Disclosure (раскрывающийся блок)<br>lowercase, коротко<br>Раскрыть витрину компонентов оформления |
| settings.theme.sandbox.section_header | заголовок раздела | section heading | appearance.rs:247 — образец текста (SectionHeader)<br>lowercase, коротко<br>Демо-образец типографики |
| settings.theme.sandbox.body | основной текст · 13,5 px | body text · 13,5 px | appearance.rs:251 — образец текста (Body)<br>lowercase, без ограничений<br>Демо-образец основного текста |
| settings.theme.sandbox.caption | подпись и метаданные · 12 px | caption and metadata · 12 px | appearance.rs:255 — образец текста (Caption)<br>lowercase, без ограничений<br>Демо-образец подписи |
| settings.theme.sandbox.btn.hero | главная | primary | appearance.rs:263 — образец кнопки (Primary/Hero)<br>lowercase, коротко<br>Демо-кнопка главной |
| settings.theme.sandbox.btn.secondary | обычная | secondary | appearance.rs:268 — образец кнопки (Secondary)<br>lowercase, коротко<br>Демо-кнопка |
| settings.theme.sandbox.btn.tonal | тональная | tonal | appearance.rs:272 — образец кнопки (Tonal)<br>lowercase, коротко<br>Демо-кнопка |
| settings.theme.sandbox.btn.ghost | незаметная | ghost | appearance.rs:275 — образец кнопки (Ghost)<br>lowercase, коротко<br>Демо-кнопка |
| settings.theme.sandbox.btn.outline | контурная | outline | appearance.rs:278 — образец кнопки (Outline)<br>lowercase, коротко<br>Демо-кнопка |
| settings.theme.sandbox.btn.small | маленькая | small | appearance.rs:281 — образец кнопки (Small)<br>lowercase, коротко<br>Демо-кнопка |
| settings.theme.sandbox.btn.disabled | недоступно | disabled | appearance.rs:284 — образец кнопки (disabled)<br>lowercase, коротко<br>Демо-кнопка неактивного состояния |
| settings.theme.sandbox.btn.icon.close | закрыть | close | appearance.rs:285 (label), 288 (tooltip) — образец иконки-кнопки<br>lowercase, коротко<br>Демо-иконка закрытия |
| settings.theme.sandbox.search | поиск по настройкам | search settings | appearance.rs:295 — плейсхолдер образца SearchBar<br>lowercase, без ограничений<br>Демо-плейсхолдер поиска (без многоточия — отличается от settings.search.placeholder) |
| settings.theme.sandbox.omnibox | ссылка или название трека | link or track name | appearance.rs:304 — плейсхолдер образца Omnibox<br>lowercase, без ограничений<br>Демо-плейсхолдер строки ссылки |
| settings.theme.sandbox.opt.max | макс | max | appearance.rs:311 — опция сегмента «качество видео»<br>lowercase, ≤1–2 коротких слова<br>Демо-опция «максимальное качество» |
| settings.theme.sandbox.row.quality | качество видео | video quality | appearance.rs:315 — SettingRow (название)<br>lowercase, коротко<br>Демо-строка настройки |
| settings.theme.sandbox.chip.video | видео | video | appearance.rs:321 — чип песочницы; settings_ui.rs:26 — вкладка «видео»; appearance.rs:378 — элемент перетаскиваемого списка<br>lowercase, ≤1–2 коротких слова<br>Одно слово «видео» используется как вкладка настроек, чип и элемент списка |
| settings.theme.sandbox.chip.music | музыка | music | appearance.rs:322 — чип песочницы; appearance.rs:378 — элемент перетаскиваемого списка<br>lowercase, ≤1–2 коротких слова<br>Демо-чип «музыка» |
| settings.theme.sandbox.chip.done | готовые | done | appearance.rs:323 — чип песочницы<br>lowercase, ≤1–2 коротких слова<br>Демо-чип «готовые» |
| settings.theme.sandbox.row.folder | папка загрузок | download folder | appearance.rs:331 — SettingRow (название)<br>lowercase, коротко<br>Демо-строка (дублирует settings.row.folder.name) |
| settings.theme.sandbox.row.folder.help | путь к папке и действия выровнены по общей оси строки | the folder path and actions line up on the same axis | appearance.rs:333 — SettingRow.help<br>lowercase, без ограничений<br>Демо-подсказка строки |
| settings.theme.sandbox.row.check | автоматическая проверка | auto-check | appearance.rs:343 — SettingRow (название)<br>lowercase, коротко<br>Демо-строка с переключателем |
| settings.theme.sandbox.row.check.caption | спокойный M3 Switch без дополнительного акцента | subtle m3 switch with no extra accent | appearance.rs:344 — SettingRow.caption<br>lowercase, без ограничений<br>Демо-подпись под названием строки |
| settings.theme.sandbox.badge.ok | готово | done | appearance.rs:348 — бейдж Ok (совпадает с кнопкой «готово» settings_ui.rs:1533)<br>lowercase, ≤1–2 коротких слова<br>Демо-бейдж успеха |
| settings.theme.sandbox.badge.warn | внимание | caution | appearance.rs:349 — бейдж Warn<br>lowercase, ≤1–2 коротких слова<br>Демо-бейдж предупреждения |
| settings.theme.sandbox.badge.error | ошибка | error | appearance.rs:350 — бейдж Error<br>lowercase, ≤1–2 коротких слова<br>Демо-бейдж ошибки |
| settings.theme.sandbox.badge.neutral | ожидание | waiting | appearance.rs:351 — бейдж Neutral<br>lowercase, ≤1–2 коротких слова<br>Демо-бейдж ожидания |
| settings.theme.sandbox.section.nav | навигация m3 pill | m3 pill navigation | appearance.rs:357 — заголовок секции песочницы<br>lowercase, коротко<br>Демо-заголовок навигации |
| settings.theme.sandbox.nav.download | скачать | download | appearance.rs:360 (измерение ширины), 367 — NavPillItem<br>lowercase, коротко<br>Демо-пилюля «скачать» (мастер-подпись навигации — app.rs, блок 1; сравнение ui_kit.rs:1824) |
| settings.theme.sandbox.nav.subs | подписки | subscriptions | appearance.rs:360 (измерение), 368 — NavPillItem<br>lowercase, коротко<br>Демо-пилюля «подписки» (мастер-подпись — навигация app.rs, блок 1) |
| settings.theme.sandbox.nav.journal | журнал | log | appearance.rs:360 — массив labels (только измерение ширины навигации)<br>lowercase, коротко<br>Демо-метка «журнал»; сама пилюля рендерится в навигации (app.rs, блок 1) |
| settings.theme.sandbox.section.reorder | перетаскиваемый список | reorderable list | appearance.rs:374 — заголовок секции песочницы<br>lowercase, коротко<br>Демо-заголовок ReorderableList |
| settings.theme.sandbox.reorder.archive | архив | archive | appearance.rs:378 — элемент перетаскиваемого списка<br>lowercase, ≤1–2 коротких слова<br>Демо-элемент «архив» («видео», «музыка», «подписки» — выше) |

### ui_kit.rs — UI-кит

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| uikit.cmp.nav.download | скачать | download | ui_kit.rs:1824 — сравнение self.label == "скачать" (особая отрисовка иконки download-tray)<br>lowercase, коротко<br>Литерал для сравнения с подписью навигационной пилюли; мастер-строка «скачать» рендерится в навигации (app.rs, блок 1) |

## 3. Desktop guide, CLI and companion windows

### rust/desktop/src/bin/gui/music_guide.rs — интерактивная шпаргалка (guide.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| guide.banner.ready | источники: готовы {ready} из {total} основных | sources: {ready} of {total} main sources ready | music_guide.rs:79<br>lowercase, без ограничений<br>подпись-капшн плашки готовности под пресетами; {ready}/{total} — числа |
| guide.banner.link | как выжать максимум? | how do i get the best quality? | music_guide.rs:85<br>кнопка-ссылка: lowercase (3 слова — стиль уже задан оригиналом)<br>кликабельная ссылка в плашке, открывает шпаргалку |
| guide.banner.hide | скрыть плашку | hide banner | music_guide.rs:88<br>кнопка: lowercase, ≤1–2 слова<br>tooltip крестика плашки готовности |
| guide.chip | ? гид | ? guide | music_guide.rs:102<br>кнопка: lowercase, ≤1–2 слова<br>чип слева от кнопки папки на главном экране; `?` держать ASCII — в значковом шрифте он рисуется иконкой-тофу |
| guide.tooltip | шпаргалка по источникам и качеству | guide to sources and quality | music_guide.rs:105, 119<br>подсказка: lowercase, без ограничений<br>tooltip чипа `? гид` и кнопки на вкладке «аккаунты и доступ» |
| guide.accounts.btn | ? какие аккаунты нужны | ? which accounts do i need | music_guide.rs:116<br>кнопка: lowercase<br>кнопка `? какие аккаунты нужны` в верхней части вкладки аккаунтов; `?` — ASCII |
| guide.close | закрыть | close | music_guide.rs:177<br>кнопка: lowercase, 1 слово<br>tooltip крестика модального окна шпаргалки |
| guide.title | шпаргалка по источникам и качеству | guide to sources and quality | music_guide.rs:173<br>lowercase, без ограничений<br>заголовок модального окна (PageTitle); тот же текст, что в guide.tooltip |
| guide.card.base | база на каждый день — быстро и без заморочек (средний / высокий) | everyday picks — fast and easy (medium / high) | music_guide.rs:189<br>lowercase, без ограничений<br>заголовок первой карточки; «средний / высокий» — имена пресетов |
| guide.vk.name | вк | vk | music_guide.rs:194<br>lowercase<br>название источника в строке карточки |
| guide.vk.desc | находит 70%+ любых треков, ремиксов и русской сцены за ~8 сек. лучшая база для старта. | finds 70%+ of tracks, including remixes and russian releases in ~8 sec. start here. | music_guide.rs:195<br>lowercase, без ограничений<br>описание источника ВК |
| guide.status.active | ✓ активен | ✓ active | music_guide.rs:197, 212, 257<br>бейдж: lowercase, ≤1–2 слова<br>зелёный статус источника: ВК, Яндекс Музыка, khinsider |
| guide.status.off | выключено | off | music_guide.rs:199, 214<br>бейдж: lowercase<br>вход есть, но источник выключен галочкой (ВК, Яндекс) |
| guide.btn.login | войти | sign in | music_guide.rs:201, 216<br>кнопка: lowercase, 1 слово<br>быстрое действие на строке ВК / Яндекс, уводит в «аккаунты и доступ» |
| guide.yandex.name | яндекс музыка | yandex music | music_guide.rs:209<br>lowercase<br>название источника |
| guide.yandex.desc | с подпиской плюс мгновенно отдаёт официальный cd-flac за 5–8 сек. | with plus you get official cd-quality flac in 5–8 sec. | music_guide.rs:210<br>lowercase; аббр. FLAC — капс<br>описание Яндекс Музыки; «плюс» — подписка Яндекс Плюс |
| guide.netease.name | netease (шлюз) | netease (gateway) | music_guide.rs:224<br>lowercase<br>название источника |
| guide.netease.desc | работает сразу из коробки без входа: бесплатно тянет мировой и азиатский flac. | works without signing in: free flac from global and asian catalogs. | music_guide.rs:225<br>lowercase; аббр. FLAC — капс<br>описание netease |
| guide.status.oob | ✓ из коробки | ✓ ready | music_guide.rs:226, 235<br>бейдж: lowercase, ≤1–2 слова<br>netease и hitmoz работают без входа |
| guide.hitmoz.name | hitmoz | hitmoz | music_guide.rs:233<br>lowercase<br>название источника |
| guide.hitmoz.desc | в «среднем» качает русские и поп-треки за секунды из коробки, даже без аккаунтов; только lossy (mp3). | on «medium» it grabs russian and pop tracks in seconds out of the box, no account needed; lossy only (mp3). | music_guide.rs:234<br>lowercase; аббр. MP3 — капс<br>описание hitmoz; «среднем» — имя пресета |
| guide.card.hires | охота за честным flac, hi-res 24-bit и редкостями (высокий / hi-res) | find genuine flac, 24-bit hi-res and rarities (high / hi-res) | music_guide.rs:242<br>lowercase; аббр. FLAC — капс<br>заголовок второй карточки; «высокий / hi-res» — имена пресетов |
| guide.soulseek.name | soulseek | soulseek | music_guide.rs:246<br>lowercase<br>название источника |
| guide.soulseek.desc | главная p2p-сеть аудиофилов (винил-рипы 24/192, редкие японские cd, инди). регистрация не нужна — просто впиши любой придуманный логин и пароль в настройках. | the go-to p2p network for audiophiles (24/192 vinyl rips, rare japanese cds, indie). no registration — just pick a username and password in settings. | music_guide.rs:247<br>lowercase, без ограничений<br>описание soulseek |
| guide.status.configured | ✓ настроен | ✓ set up | music_guide.rs:249, 308<br>бейдж: lowercase<br>soulseek: логин/пароль введены; torznab: поле заполнено |
| guide.btn.enter_login | ввести логин | enter login | music_guide.rs:251<br>кнопка: lowercase, ≤1–2 слова<br>soulseek ещё не настроен |
| guide.khinsider.name | khinsider | khinsider | music_guide.rs:263<br>lowercase<br>название источника |
| guide.khinsider.desc | крупнейший архив игровых саундтреков (ost) во flac. нужно один раз кликнуть галочку cloudflare. | the largest archive of game soundtracks (osts) in flac. just complete the cloudflare check once. | music_guide.rs:264<br>lowercase; аббр. FLAC — капс<br>описание khinsider |
| guide.status.refresh | нужно обновить | update needed | music_guide.rs:258<br>бейдж: lowercase, ≤1–2 слова<br>khinsider: сессия cloudflare истекла |
| guide.status.verify | пройти проверку | verify | music_guide.rs:259<br>кнопка: lowercase, ≤1–2 слова<br>khinsider: проверка cloudflare не пройдена |
| guide.bandcamp_zvuk.name | bandcamp и звук | bandcamp and zvuk | music_guide.rs:282<br>lowercase<br>название объединённой строки (bandcamp + Звук) |
| guide.bandcamp_zvuk.desc | бесплатные ($0) инди-релизы bandcamp и архив internet archive работают сами; вход нужен только для купленных альбомов bandcamp или русского flac по токену сберпрайма. | free ($0) indie releases from bandcamp and the internet archive work out of the box; sign in only for bandcamp purchases or russian flac with a sberprime token. | music_guide.rs:283<br>lowercase; аббр. FLAC — капс<br>описание; «сберпрайм» — токен Звука |
| guide.status.done | ✓ готово | ✓ ready | music_guide.rs:274<br>бейдж: lowercase<br>bandcamp и звук настроены вместе |
| guide.btn.setup | настроить | set up | music_guide.rs:276, 278, 310<br>кнопка: lowercase, 1 слово<br>действие на строках «bandcamp и звук» и «torznab» |
| guide.card.torrents | торрент-индексаторы (необязательно) | torrent indexers (optional) | music_guide.rs:290<br>lowercase, без ограничений<br>заголовок третьей карточки шпаргалки |
| guide.trackers.name | трекеры | trackers | music_guide.rs:293<br>lowercase<br>название строки открытых трекеров |
| guide.trackers.desc | открытые трекеры уже встроены. | public trackers are built in. | music_guide.rs:294<br>lowercase<br>описание трекеров |
| guide.status.active_pl | ✓ активны | ✓ active | music_guide.rs:296<br>бейдж: lowercase, ≤1–2 слова<br>трекеры доступны (p2p есть) |
| guide.status.no_p2p | нет p2p | no p2p | music_guide.rs:298<br>бейдж: lowercase, ≤1–2 слова<br>нейтральная пометка: p2p недоступен |
| guide.torznab.name | torznab | torznab | music_guide.rs:305<br>lowercase<br>название строки |
| guide.torznab.desc | поле torznab (prowlarr / jackett) нужно только тем, у кого уже есть свой сервер для rutracker и закрытых трекеров — обычному пользователю ставить ничего не нужно. | torznab (prowlarr / jackett) is for advanced setups, like an existing indexer for rutracker or private trackers — most users don't need to install anything. | music_guide.rs:306<br>lowercase, без ограничений<br>описание torznab |

### rust/desktop/src/bin/vgd.rs — CLI: справка --help (cli.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| cli.help.01 | `{APP_NAME} {APP_VERSION}: скачивание с YouTube.` | `{APP_NAME} {APP_VERSION}: download from youtube.` | vgd.rs:16<br>lowercase, без ограничений<br>первая строка справки; {APP_NAME} = Very Good Downloader |
| cli.help.02 | `Использование: vgd [параметры] <ссылка> [<ссылка> ...]` | `usage: vgd [options] <url> [<url> ...]` | vgd.rs:18<br>lowercase<br>шаблон вызова; vgd и ключи не переводить |
| cli.help.03 | `Ссылки: YouTube и другие сайты (через yt-dlp), либо magnet-ссылка BitTorrent` | `links: youtube and other sites (via yt-dlp), or a bittorrent magnet link` | vgd.rs:20<br>lowercase<br>пояснение какие ссылки принимает |
| cli.help.04 | `        (magnet:?xt=… — скачаются FLAC-файлы раздачи в папку «Музыка»)` | `        (magnet:?xt=… — download the torrent's flac files to «Music»)` | vgd.rs:21<br>lowercase<br>продолжение строки про magnet; «Музыка» — имя папки |
| cli.help.05 | `  -o, --out <папка>        папка (сейчас: {out})` | `  -o, --out <dir>          download folder (current: {out})` | vgd.rs:23<br>lowercase<br>{out} — текущее значение настройки |
| cli.help.06 | `  -e, --edit <формат>      копия для монтажа: none / h264 / prores (сейчас: {edit})` | `  -e, --edit <format>      editing copy: none / h264 / prores (current: {edit})` | vgd.rs:24<br>lowercase<br>ключи none/h264/prores не переводить |
| cli.help.07 | `      --edit-only          сохранить сразу в формате -e, без оригинала MKV` | `      --edit-only          save in the -e format only, without the original mkv` | vgd.rs:25<br>lowercase<br>описание --edit-only |
| cli.help.08 | `      --preset <название>  пресет настроек из окна программы (остальные ключи — поверх него)` | `      --preset <name>      preset from the app (other flags — override preset values)` | vgd.rs:26<br>lowercase<br>описание --preset |
| cli.help.09 | `  -r, --max-height <N>     макс. разрешение по меньшей стороне: 1080, 720… (0 — без ограничения)` | `  -r, --max-height <N>     max. resolution on the shorter side: 1080, 720… (0 — unlimited)` | vgd.rs:27<br>lowercase<br>описание --max-height |
| cli.help.10 | `  -f, --max-fps <N>        макс. fps (0 — без ограничения); если формата нет — пересчёт ffmpeg` | `  -f, --max-fps <N>        max. fps (0 — unlimited); if unavailable — re-encode with ffmpeg` | vgd.rs:28<br>lowercase<br>описание --max-fps |
| cli.help.11 | `  -c, --cookies <браузер>  куки для 18+/закрытых: {browsers}, none или путь к cookies.txt` | `  -c, --cookies <browser>  cookies for 18+/private videos: {browsers}, none or a path to cookies.txt` | vgd.rs:29<br>lowercase<br>{browsers} — список имён браузеров из настроек |
| cli.help.12 | `      --sub-langs <языки>  языки субтитров, например ru,en` | `      --sub-langs <langs>  subtitle languages, for example ru,en` | vgd.rs:30<br>lowercase<br>описание --sub-langs |
| cli.help.13 | `      --no-playlist        из ссылки с плейлистом брать только само видео` | `      --no-playlist        download only the video from a playlist link` | vgd.rs:31<br>lowercase<br>описание --no-playlist |
| cli.help.14 | `      --no-subs            не качать субтитры` | `      --no-subs            skip subtitles` | vgd.rs:32<br>lowercase<br>описание --no-subs |
| cli.help.15 | `      --no-thumb           не сохранять обложку` | `      --no-thumb           skip thumbnails` | vgd.rs:33<br>lowercase<br>описание --no-thumb |
| cli.help.16 | `      --no-sort            не раскладывать по папкам Тема/Канал` | `      --no-sort            don't sort into Тема/Канал folders` | vgd.rs:34<br>lowercase<br>описание --no-sort; Тема/Канал — имена папок сортировки |
| cli.help.17 | `      --sort-existing      разложить по папкам уже скачанные файлы в папке -o и выйти` | `      --sort-existing      organize existing downloads in the -o folder and exit` | vgd.rs:35<br>lowercase<br>описание --sort-existing |
| cli.help.18 | `  -y, --yes                не спрашивать подтверждения` | `  -y, --yes                skip confirmation` | vgd.rs:36<br>lowercase<br>описание --yes |
| cli.help.19 | `  -U, --update             обновить yt-dlp` | `  -U, --update             update yt-dlp` | vgd.rs:37<br>lowercase<br>описание --update |
| cli.help.20 | `      --limit <N>          из плейлиста брать только первые N треков/видео` | `      --limit <N>          take only the first N tracks/videos in a playlist` | vgd.rs:38<br>lowercase<br>описание --limit |
| cli.help.21 | `      --section <с-до>     только фрагмент, например 1:30-2:45 (или 90-165)` | `      --section <from-to>  download only a clip, for example 1:30-2:45 (or 90-165)` | vgd.rs:39<br>lowercase<br>описание --section |
| cli.help.22 | `      --audio              только звук` | `      --audio              audio only` | vgd.rs:40<br>lowercase<br>описание --audio |
| cli.help.23 | `      --split-tracks       микс/альбом одним видео → отдельные треки по главам или таймкодам` | `      --split-tracks       single-video mix/album → separate tracks by chapters or timestamps` | vgd.rs:41<br>lowercase<br>описание --split-tracks |
| cli.help.24 | `      --sponsorblock       вырезать спонсорские вставки` | `      --sponsorblock       cut sponsored segments` | vgd.rs:42<br>lowercase<br>описание --sponsorblock |
| cli.help.25 | `      --chapters           разбить видео по главам на отдельные файлы` | `      --chapters           save each video chapter as a separate file` | vgd.rs:43<br>lowercase<br>описание --chapters |
| cli.help.26 | `  vgd bench <ссылка>       глубокий бенчмарк источников: каждый трек через каждый источник` | `  vgd bench <url>          benchmark sources in depth: try every track on every source` | vgd.rs:45<br>lowercase<br>подкоманда bench |
| cli.help.27 | `                            --out <папка>          папка артефактов (по умолчанию ./bench_out)` | `                            --out <dir>            results folder (default ./bench_out)` | vgd.rs:46<br>lowercase<br>опция bench --out |
| cli.help.28 | `                            --limit <N>            только первые N треков (например 100)` | `                            --limit <N>            first N tracks only (for example 100)` | vgd.rs:47<br>lowercase<br>опция bench --limit |
| cli.help.29 | `                            --sources <a,b,…>      источники из {sources} (по умолчанию все активные)` | `                            --sources <a,b,…>      use sources from {sources} (default all active sources)` | vgd.rs:48<br>lowercase<br>опция bench --sources; {sources} — список ключей источников |
| cli.help.30 | `                            --format <flac\|as-is>  режим запроса (по умолчанию flac)` | `                            --format <flac\|as-is>  requested format (default flac)` | vgd.rs:49<br>lowercase<br>опция bench --format; `\|` внутри <flac\|as-is> экранирован для таблицы |
| cli.help.31 | `                            --keep-files           не удалять скачанные аудиофайлы после замеров` | `                            --keep-files           keep downloaded audio files after measuring` | vgd.rs:50<br>lowercase<br>опция bench --keep-files |
| cli.help.32 | `                            --resume               дописывать bench_raw.jsonl, пропуская готовое (по умолчанию вкл)` | `                            --resume               append to bench_raw.jsonl, skipping completed work (on by default)` | vgd.rs:51<br>lowercase<br>опция bench --resume |
| cli.help.33 | `                            --no-resume            начать бенчмарк заново` | `                            --no-resume            start a fresh benchmark run` | vgd.rs:52<br>lowercase<br>опция bench --no-resume |
| cli.help.34 | `  vgd yandex               войти в Яндекс Музыку (кодом) — звук прямо с Яндекса и поиск там` | `  vgd yandex               sign in to yandex music (with a code) — download and search directly on yandex` | vgd.rs:53<br>lowercase<br>подкоманда yandex |
| cli.help.35 | `  vgd spotify              поставить кнопки «скачать» в приложение Spotify (Spicetify; совместимо со SpotX)` | `  vgd spotify              add «download» buttons to spotify (spicetify; compatible with spotx)` | vgd.rs:54<br>lowercase<br>подкоманда spotify |
| cli.help.36 | `  vgd sync                 проверить подписки (из окна программы) и скачать новые видео —` | `  vgd sync                 check the app's subscriptions (set in the app) and download new videos —` | vgd.rs:55<br>lowercase<br>подкоманда sync, первая строка |
| cli.help.37 | `                           удобно для Планировщика заданий Windows` | `                           useful with windows task scheduler` | vgd.rs:56<br>lowercase<br>подкоманда sync, вторая строка |
| cli.help.38 | `      --music-format <ф>   музыка: best (как есть) / mp3 / m4a / flac` | `      --music-format <fmt> music: best (as is) / mp3 / m4a / flac` | vgd.rs:57<br>lowercase<br>описание --music-format |
| cli.help.39 | `      --source-priority <список>  строгий порядок через запятую: vk,yandex,ytmusic,soundcloud,audius,youtube,soulseek,trackers` | `      --source-priority <list>  strict comma-separated order: vk,yandex,ytmusic,soundcloud,audius,youtube,soulseek,trackers` | vgd.rs:58<br>lowercase<br>описание --source-priority; ключи источников не переводить |
| cli.help.40 | `      --no-custom-source-priority  использовать обычный автоматический порядок источников` | `      --no-custom-source-priority  use the default automatic source order` | vgd.rs:59<br>lowercase<br>описание --no-custom-source-priority |
| cli.help.41 | `      --no-substitutes     не искать замену трекам, недоступным на самом сервисе (VK, SoundCloud…)` | `      --no-substitutes     skip tracks unavailable at source, without looking elsewhere (vk, soundcloud…)` | vgd.rs:60<br>lowercase<br>описание --no-substitutes |
| cli.help.42 | `      --no-verify          не сверять найденную замену по звуку с отрывком оригинала (Deezer)` | `      --no-verify          don't compare replacements against an audio preview of the original (deezer)` | vgd.rs:61<br>lowercase<br>описание --no-verify |
| cli.help.43 | `      --watch [папка]      показывать прогресс фоновой загрузки (по download_log.txt)` | `      --watch [dir]        show background download progress (from download_log.txt)` | vgd.rs:62<br>lowercase<br>описание --watch |
| cli.help.44 | `  -h, --help               эта справка` | `  -h, --help               show this help` | vgd.rs:63<br>lowercase<br>описание --help |

### rust/desktop/src/bin/vgd.rs — CLI: сообщения (cli.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| cli.err.edit | --edit: ожидается none, h264 или prores, а не «{v}» | --edit: expected none, h264 or prores, not «{v}» | vgd.rs:165<br>CLI: lowercase, без ограничений<br>ошибка неверного значения --edit; «{v}» — введённое значение |
| cli.err.help_hint | Справка: vgd --help | help: vgd --help | vgd.rs:227<br>lowercase<br>вторая строка вывода `vgd: {e}` после ошибки разбора аргументов (stderr) |
| cli.msg.yandex_code | Откройте {url} и введите код: {code} | open {url} and enter code: {code} | vgd.rs:233<br>lowercase<br>stdout при `vgd yandex`: код подтверждения для входа в Яндекс Музыку |
| cli.msg.yandex_done | Вход в Яндекс Музыку выполнен. | signed in to yandex music. | vgd.rs:240<br>lowercase<br>успех `vgd yandex` |
| cli.err.no_preset | vgd: нет пресета «{name}». Есть: {список} | vgd: preset «{name}» not found. available: {список} | vgd.rs:278–285<br>lowercase<br>вместо {список} — имена пресетов через запятую, если их нет — «—» |
| cli.err.bench_flags | vgd: --sources/--format/--keep-files работают только с подкомандой bench | vgd: --sources/--format/--keep-files are only valid with the bench subcommand | vgd.rs:298<br>lowercase<br>эти ключи переданы без `vgd bench` |
| cli.err.ytdlp_update | Не удалось обновить yt-dlp: {e} | couldn't update yt-dlp: {e} | vgd.rs:307<br>lowercase<br>ошибка --update |
| cli.err.unknown_source | vgd: неизвестный источник «{key}» | vgd: unknown source «{key}» | vgd.rs:338<br>lowercase<br>--source-priority содержит неизвестный ключ источника |
| cli.err.empty_priority | vgd: --source-priority: список источников пуст | vgd: --source-priority: empty source list | vgd.rs:346<br>lowercase<br>--source-priority без валидных ключей |
| cli.msg.cancelled | Отменено. | canceled. | vgd.rs:432<br>lowercase<br>Ctrl+C во время загрузки (код выхода 130) |
| cli.err.bench_need_url | vgd bench: нужна ссылка на плейлист или vgdlist:путь | vgd bench: enter a playlist link or vgdlist:путь | vgd.rs:457<br>lowercase<br>bench запущен без ссылки |
| cli.msg.bench_first | vgd bench: беру только первую ссылку — «{url}» | vgd bench: using only the first link — «{url}» | vgd.rs:461<br>lowercase<br>предупреждение, передано несколько ссылок |
| cli.err.bench_resolve | vgd bench: ссылка не разворачивается в список треков этим путём (SoundCloud/YouTube Music плейлисты сюда не подходят) — дайте Spotify/Deezer/Apple/Яндекс или vgdlist:файл | vgd bench: can't expand this link into a tracklist (soundcloud/youtube music playlists aren't supported here) — use spotify/deezer/apple/yandex or vgdlist:файл | vgd.rs:492–495<br>lowercase<br>в исходнике строка перенесена `\`+пробелами, текст единый; stderr |
| cli.err.bench_empty | vgd bench: в ссылке нет треков | vgd bench: no tracks in the link | vgd.rs:500<br>lowercase<br>список треков пуст |
| cli.msg.bench_start | ▶ bench: {n} треков, режим {режим}, источники: {список} | ▶ bench: {n} tracks, mode {режим}, sources: {список} | vgd.rs:513–522<br>lowercase<br>старт bench; {n} — число треков, {режим} — метка формата |
| cli.msg.bench_all_active | все активные | all active | vgd.rs:518<br>lowercase<br>подставляется вместо {список} в cli.msg.bench_start, когда --sources не задан |
| cli.msg.bench_done | ✔ Готово: {путь bench_summary.md} | ✔ done: {путь bench_summary.md} | vgd.rs:525–528<br>lowercase<br>итог bench: путь к сводке |
| cli.msg.bench_raw | Сырые данные: {путь bench_raw.jsonl} | raw data: {путь bench_raw.jsonl} | vgd.rs:529<br>lowercase<br>вторая строка итога bench: путь к сырым данным |
| cli.msg.no_subs | Подписок нет — добавьте их в окне программы, вкладка «подписки». | no subscriptions — add some in the app, under «subscriptions». | vgd.rs:542<br>lowercase<br>`vgd sync` без подписок |
| cli.msg.no_unsorted | В корне папки нет неразложенных видео, скачанных программой. | in the top-level folder, there are no unsorted videos from this app. | vgd.rs:605<br>lowercase<br>`vgd --sort-existing`: нечего раскладывать |
| cli.msg.sort_confirm | Переместить {n} файл(ов)? [y/N] | move {n} file(s)? [y/N] | vgd.rs:609<br>lowercase<br>вопрос подтверждения раскладки; ответ читается из stdin, принимаются y и «д» |

### rust/desktop/src/ipc.rs — IPC/LAN-протокол ПК-стороны (ipc.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ipc.pair.bad_code | код не найден, просрочен или уже использован | code not found, expired or already used | ipc.rs:120<br>lowercase<br>причина отказа `POST /pair`: ошибочный одноразовый код; уходит телефону как `error` и показывается в настройках ПК |
| ipc.lan.fw_hint | мост с телефоном включён, но брандмауэр Windows может блокировать порт {PORT}: разрешите входящие подключения для vgd-gui.exe на порту {PORT} (правило «{LAN_RULE_NAME}» добавится само при запуске от имени администратора) | the phone bridge is on, but windows firewall may block port {PORT}: allow inbound connections for vgd-gui.exe on port {PORT} (the «{LAN_RULE_NAME}» rule is added automatically when run as administrator) | ipc.rs:446–450<br>lowercase, без ограничений<br>подсказка про брандмауэр в настройках LAN-моста; {PORT} = 38517, {LAN_RULE_NAME} = VGD LAN bridge (38517) — само имя правила латиницей, не переводить |
| ipc.pair.too_big | слишком большое тело | request body too large | ipc.rs:771<br>lowercase<br>ошибка `POST /pair`: тело больше 16 КиБ |
| ipc.pair.no_json | нет json {"one_time_code":…} | missing json {"one_time_code":…} | ipc.rs:774<br>lowercase<br>ошибка `POST /pair`: тело не разобралось как JSON |
| ipc.pair.no_code | нет одноразового кода | missing one-time code | ipc.rs:778<br>lowercase<br>ошибка `POST /pair`: поле one_time_code пустое |

### rust/desktop/src/vk_web.rs — окно входа VK (webview.vk.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| webview.vk.title | Вход в VK — Very Good Downloader | vk sign-in — very good downloader | vk_web.rs:242<br>заголовок окна; стиль Desktop — lowercase<br>заголовок окна входа в VK (WebView2) |
| webview.err.no_gui | не найдено окно программы | app window not found | vk_web.rs:56, khinsider_web.rs:44<br>lowercase<br>не нашли exe окна для запуска окна входа (VK и Khinsider) |
| webview.vk.err.no_gui_agent | не найдено окно программы для поиска в VK | app window for vk search not found | vk_web.rs:78<br>lowercase<br>не нашли exe для скрытого агента поиска |
| webview.vk.err.spawn | не запустился поиск VK: {e} | couldn't start vk search: {e} | vk_web.rs:85<br>lowercase<br>процесс агента не стартовал |
| webview.vk.err.no_login | нет входа в VK — «настройки → музыка → войти в VK» | not signed in to vk — «settings → music → vk sign-in» | vk_web.rs:115<br>lowercase<br>агент сообщил, что пользователь не вошёл в VK; путь по настройкам |
| webview.vk.err.no_webview | страница VK не загрузилась (нет связи или нужен WebView2) | vk page didn't load (offline or webview2 required) | vk_web.rs:121<br>lowercase<br>таймаут ожидания состояния страницы |
| webview.vk.err.pipe | поиск VK прервался | vk search was interrupted | vk_web.rs:188<br>lowercase<br>stdin агента закрылся/сломался |
| webview.vk.err.timeout | VK не ответил за 30 с | vk didn't respond within 30 s | vk_web.rs:219<br>lowercase<br>таймаут ответа на поисковый запрос |

### rust/desktop/src/khinsider_web.rs — окно проверки Khinsider (webview.khinsider.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| webview.khinsider.title | Проверка KHInsider — Very Good Downloader | khinsider verification — very good downloader | khinsider_web.rs:229<br>заголовок окна; стиль Desktop — lowercase<br>заголовок окна проверки cloudflare |
| webview.khinsider.err.no_gui_agent | не найдено окно программы для страниц khinsider | app window for khinsider pages not found | khinsider_web.rs:66<br>lowercase<br>не нашли exe для скрытого агента |
| webview.khinsider.err.spawn | не запустился агент khinsider: {e} | couldn't start the khinsider agent: {e} | khinsider_web.rs:73<br>lowercase<br>процесс агента не стартовал |
| webview.khinsider.err.cf_expired_agent | cloudflare_expired: проверка cloudflare в окне агента не пройдена | cloudflare_expired: cloudflare check in the agent window didn't pass | khinsider_web.rs:119<br>lowercase; машинный префикс `cloudflare_expired:` не переводить<br>проверка не пройдена за отведённое время; префикс распознаётся кодом |
| webview.khinsider.err.no_webview | страница khinsider не загрузилась (нет связи или нужен webview2) | khinsider page didn't load (offline or webview2 required) | khinsider_web.rs:121<br>lowercase<br>таймаут ожидания состояния страницы |
| webview.khinsider.err.pipe | запрос khinsider прервался | khinsider request was interrupted | khinsider_web.rs:175<br>lowercase<br>stdin агента закрылся/сломался |
| webview.khinsider.err.timeout | khinsider не ответил за 45 с | khinsider didn't respond within 45 s | khinsider_web.rs:199<br>lowercase<br>таймаут fetch страницы |

### rust/desktop/src/spotify_app.rs — установка кнопок в Spotify (webview.spotify.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| webview.spotify.err.spawn | не удалось запустить spicetify: {e} | couldn't start spicetify: {e} | spotify_app.rs:97<br>lowercase<br>любой вызов spicetify.exe не стартовал |
| webview.spotify.err.generic | ошибка | error | spotify_app.rs:115<br>lowercase, 1 слово<br>запасной текст, если Spicetify не дал ни одной строки ошибки |
| webview.spotify.err.github | GitHub не ответил | github didn't respond | spotify_app.rs:145<br>lowercase<br>не получили ответ api.github.com |
| webview.spotify.err.no_build | на GitHub нет сборки Spicetify для Windows | no windows build of spicetify on github | spotify_app.rs:157<br>lowercase<br>в релизе нет windows-x64.zip |
| webview.spotify.log.unknown_latest | Не узнал, есть ли новый Spicetify ({e}) — оставляю {v}. | Spicetify update status unknown, couldn't check for a newer release ({e}) — keeping {v}. | spotify_app.rs:178<br>lowercase<br>журнал: не удалось проверить свежую версию, оставляем установленную {v} |
| webview.spotify.log.updating | Обновляю Spicetify {v} → {ver} (новые версии Spotify нужен свежий Spicetify)… | updating Spicetify {v} → {ver} (newer Spotify builds need a newer Spicetify)… | spotify_app.rs:187<br>lowercase<br>журнал: обновление Spicetify с {v} до {ver} |
| webview.spotify.log.installing | Ставлю Spicetify {ver}… | installing Spicetify {ver}… | spotify_app.rs:189<br>lowercase<br>журнал: первая установка Spicetify {ver} |
| webview.spotify.err.download | не удалось скачать Spicetify | couldn't download spicetify | spotify_app.rs:200<br>lowercase<br>скачивание zip не удалось |
| webview.spotify.err.unzip | не удалось распаковать Spicetify | couldn't extract spicetify | spotify_app.rs:218<br>lowercase<br>tar не распаковал zip |
| webview.spotify.err.no_exe | spicetify.exe не появился | spicetify.exe not found after extraction | spotify_app.rs:220<br>lowercase<br>после распаковки exe не найден |
| webview.spotify.log.backup_moved | Старую копию Spicetify (Spotify {ver}) отложил в {путь} | backed up the old Spicetify copy (Spotify {ver}) to {путь} | spotify_app.rs:254<br>lowercase<br>журнал: чужой backup переименован в Backup-{ver}; {путь} — куда |
| webview.spotify.err.no_spotify | Spotify для Windows не найден (нужна версия с spotify.com, не из Microsoft Store) | spotify for windows not found (use the version from spotify.com, not the microsoft store) | spotify_app.rs:277<br>lowercase<br>статус NoSpotify: обычный Spotify не установлен |
| webview.spotify.err.store | Spotify из Microsoft Store не поддерживается — поставьте версию с spotify.com | microsoft store spotify isn't supported — install the version from spotify.com | spotify_app.rs:282<br>lowercase<br>статус Store: Spotify из магазина |
| webview.spotify.err.write_ext | не записал vgd.js: {e} | couldn't write vgd.js: {e} | spotify_app.rs:296, 391<br>lowercase<br>не удалось записать файл расширения; vgd.js — имя файла, не переводить |
| webview.spotify.log.done | Кнопки «скачать» в Spotify готовы. | Spotify «download» buttons are ready. | spotify_app.rs:328<br>lowercase<br>успешная установка: статус On |
| webview.spotify.err.not_visible | Spicetify отработал, но кнопок в Spotify не видно — подробности в журнале | spicetify ran, but the buttons aren't visible in spotify — see the log for details | spotify_app.rs:331<br>lowercase<br>после apply статус не On |
| webview.spotify.log.refreshing | Обновляю кнопки «скачать» в Spotify… | refreshing «download» buttons in Spotify… | spotify_app.rs:347<br>lowercase<br>тихий авто-ремонт: обновляется аддон |
| webview.spotify.log.repairing | Spotify обновился — возвращаю кнопки «скачать»… | Spotify updated — restoring «download» buttons… | spotify_app.rs:349<br>lowercase<br>тихий авто-ремонт: Spotify затёр xpui |
| webview.spotify.err.no_spicetify | spicetify не найден — сначала установите кнопки «скачать» в spotify | spicetify not found — install the «download» buttons in spotify first | spotify_app.rs:387<br>lowercase<br>refresh_extension без установленного Spicetify |
| webview.spotify.log.writing_ext | Записываю свежий vgd.js в папку расширений Spicetify… | writing the latest vgd.js to the Spicetify extensions folder… | spotify_app.rs:393<br>lowercase<br>журнал: обновление только аддона; vgd.js не переводить |
| webview.spotify.log.addon_done | Аддон spicetify обновлён. | Spicetify add-on updated. | spotify_app.rs:396<br>lowercase<br>refresh_extension завершён |

### rust/desktop/src/lan.rs — LAN QR-мост: тексты ПК-стороны (lan.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| lan.err.encrypt | не удалось зашифровать | encryption failed | lan.rs:146<br>lowercase<br>AES-GCM `seal` не удался (sync bundle для телефона) |
| lan.err.not_json | не json | not json | lan.rs:158<br>lowercase<br>расшифровка `open`: конверт не JSON |
| lan.err.bad_version | неизвестная версия | unknown version | lan.rs:160<br>lowercase<br>расшифровка: поле v ≠ 1 |
| lan.err.nonce_b64 | nonce: не base64 | nonce: not base64 | lan.rs:165<br>lowercase; ключ `nonce:` не переводить<br>расшифровка: nonce не декодируется |
| lan.err.nonce_len | nonce: не 12 байт | nonce: expected 12 bytes | lan.rs:167<br>lowercase; ключ `nonce:` не переводить<br>расшифровка: неверная длина nonce |
| lan.err.ct_b64 | ciphertext: не base64 | ciphertext: not base64 | lan.rs:171<br>lowercase; ключ `ciphertext:` не переводить<br>расшифровка: шифротекст не декодируется |
| lan.err.bad_tag | неверный tag или ключ | invalid tag or key | lan.rs:181<br>lowercase<br>расшифровка: GCM tag не сошёлся (чужой токен/подмена) |
| lan.default_device | ПК | pc | lan.rs:234<br>имя устройства, 1 слово<br>имя ПК в QR и журнале, если не задано в настройках и нет hostname |

### rust/desktop/src/updater.rs — обновления на Windows (upd.win.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| upd.win.err.no_gui_in_zip | в архиве нет «Very Good Downloader.exe» | archive is missing «Very Good Downloader.exe» | updater.rs:59<br>lowercase<br>в распакованном portable-обновлении не найден exe |
| upd.win.err.unzip_generic | ошибка распаковки | extraction error | updater.rs:90<br>lowercase<br>запасной текст, если PowerShell не дал строку ошибки |
| upd.win.err.unzip | не удалось распаковать: {строка} | couldn't extract: {строка} | updater.rs:91<br>lowercase<br>ошибка распаковки zip с первой строкой stderr |
| upd.win.err.no_src | нет {путь} | missing {путь} | updater.rs:173<br>lowercase<br>файла установщика/распакованной папки больше нет |
| upd.win.err.launch | не удалось запустить установку: {e} | couldn't start the installer: {e} | updater.rs:206<br>lowercase<br>скрипт-помощник не стартовал |
| upd.win.log.wait_exit | обновление ({mode}): жду выхода программы, pid {pid} | update ({mode}): waiting for the app to exit, pid {pid} | updater.rs:126<br>lowercase<br>журнал скрипта; {mode} = setup/portable (латиницей, не переводить), {pid} — число |
| upd.win.log.not_exited | программа не вышла за 90 с — закрываю | app didn't exit within 90 s — closing it | updater.rs:129<br>lowercase<br>журнал: Wait-Process по таймауту, процесс принудительно остановлен |
| upd.win.log.run_setup | запускаю установщик: {src} {args} | running installer: {src} {args} | updater.rs:136<br>lowercase<br>журнал: старт Inno Setup в тихом режиме |
| upd.win.log.setup_timeout | установщик не закончил за 30 мин | installer didn't finish within 30 min | updater.rs:139<br>lowercase<br>журнал: таймаут ожидания установщика |
| upd.win.log.setup_done | установщик закончил, код {код} | installer finished, exit code {код} | updater.rs:140<br>lowercase<br>журнал: код выхода установщика |
| upd.win.log.copy_retry | копирование: {ошибка} — ещё раз | copy failed: {ошибка} — retrying | updater.rs:149<br>lowercase<br>журнал: повтор копирования файлов portable-обновления |
| upd.win.log.copied | файлы заменены: {путь} | files replaced: {путь} | updater.rs:151<br>lowercase<br>журнал: копирование удалось |
| upd.win.log.copy_failed | не удалось заменить файлы | couldn't replace files | updater.rs:151<br>lowercase<br>журнал: 30 попыток копирования не удались |
| upd.win.log.launched | запущено: {exe} | launched: {exe} | updater.rs:154<br>lowercase<br>журнал: программа запущена заново |
| upd.win.log.error | ошибка: {сообщение} | error: {сообщение} | updater.rs:157<br>lowercase<br>журнал: непойманное исключение скрипта |
| upd.win.log.run_failed | не удалось запустить: {сообщение} | couldn't start: {сообщение} | updater.rs:158<br>lowercase<br>журнал: не удалось перезапустить программу после ошибки |

### rust/desktop/src/watch.rs — просмотр фоновой загрузки (vgd --watch) (watch.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| watch.folder | Папка: {путь} | folder: {путь} | watch.rs:98<br>lowercase, без ограничений<br>первая строка экрана watch; {путь} — папка загрузок |
| watch.now | Сейчас: {что качается} | now: {что качается} | watch.rs:103<br>lowercase<br>строка текущей загрузки; {что} — сообщение из журнала |
| watch.now_item | (видео {n}) | (video {n}) | watch.rs:107<br>lowercase<br>добавка к watch.now при плейлисте; {n} = «3/25» |
| watch.bar | [{bar}] {pct}%   {speed}   осталось {eta} | [{bar}] {pct}%   {speed}   {eta} left | watch.rs:111–112<br>lowercase<br>строка прогресса с баром `█`/`░`; {eta} пусто → подставляется «—» |
| watch.done_total | Готово видео: {n} | videos done: {n} | watch.rs:116<br>lowercase<br>{n} — из архива `.ytdl_archive.txt` |
| watch.done_suffix | из {total} | of {total} | watch.rs:118<br>lowercase<br>продолжение watch.done_total, если известен размер плейлиста |
| watch.done_session | (в этом запуске: {n}) | (this session: {n}) | watch.rs:121<br>lowercase<br>продолжение watch.done_total, если скачано сейчас ≠ архиву |
| watch.errors | Ошибок: {n} | errors: {n} | watch.rs:124<br>lowercase<br>счётчик строк ошибок |
| watch.free | Свободно на диске: {free} ГБ | free disk space: {free} gb | watch.rs:126<br>lowercase; аббр. ГБ оставить<br>свободное место на диске |
| watch.recent | Последние: | recent: | watch.rs:130<br>lowercase<br>заголовок списка последних скачанных файлов |
| watch.last_error | Последняя ошибка: | last error: | watch.rs:147<br>lowercase<br>заголовок последней ошибки из журнала |
| watch.finished | Загрузка завершена. | download complete. | watch.rs:156<br>lowercase<br>в хвосте журнала есть «Готово:»/«Новых видео нет» |
| watch.refresh | Обновляется каждые 2 с · Ctrl+C — закрыть просмотр (загрузка продолжится) | refreshes every 2 s · ctrl+c — close this view (downloads keep running) | watch.rs:158<br>lowercase<br>нижняя строка экрана, пока загрузка идёт |
| watch.match.done | Скачано: | downloaded: | watch.rs:71, 133<br>маркер журнала: lowercase<br>префикс готовых строк `download_log.txt`; должен совпадать с текстом загрузчика (vgd_core::downloader), переводить синхронно с ним |
| watch.match.error | Ошибка | error | watch.rs:76<br>маркер журнала<br>префикс строк ошибок `download_log.txt`; синхронно с загрузчиком |
| watch.match.playlist | Плейлист «{имя}»: {n} | playlist «{имя}»: {n} | watch.rs:82–83<br>маркер журнала<br>пара маркеров `Плейлист «` и `»: `; из хвоста после `»: ` берётся число треков; синхронно с загрузчиком |
| watch.match.finished | Готово: | done: | watch.rs:153<br>маркер журнала<br>признак конца загрузки в журнале; синхронно с загрузчиком |
| watch.match.no_new | Новых видео нет | no new videos | watch.rs:153<br>маркер журнала<br>признак «нечего качать» в журнале; синхронно с загрузчиком |

### rust/desktop/src/opener.rs — открытие файлов/папок загрузки (opener.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| opener.err.no_files | у загрузки нет файлов | download has no files | opener.rs:106<br>lowercase<br>Target::Missing: список файлов пуст |
| opener.err.gone | файла и папки больше нет: {путь} | the file and folder are gone: {путь} | opener.rs:127<br>lowercase<br>Target::Missing: не осталось ни файла, ни его папки |

### rust/desktop/src/appinfo.rs — сведения о программе (appinfo.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| appinfo.browser.yandex | Яндекс.Браузер | yandex.browser | appinfo.rs:30<br>название, капитализация как у бренда<br>имя браузера в списке установки расширения (настройки) |
| appinfo.err.no_ext_dir | папка расширения не найдена рядом с программой | extension folder not found next to the app | appinfo.rs:149<br>lowercase<br>install_extension_files: нет исходной папки extension |
| appinfo.err.copy_ext | не удалось скопировать расширение: {e} | couldn't copy the extension: {e} | appinfo.rs:165<br>lowercase<br>копирование файлов расширения не удалось |

### rust/desktop/src/theme/guide.rs и theme/guide_files.rs — гайд по темам (guide.theme.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| guide.theme.dir | инструкция | guide | guide.rs:12; guide_files.rs:4–49 (префикс 45 путей)<br>имя папки<br>папка с картинками внутри папки тем; менять синхронно с guide_files.rs |
| guide.theme.html | КАК СДЕЛАТЬ ТЕМУ.html | КАК СДЕЛАТЬ ТЕМУ.html | guide.rs:13; guide_files.rs:3<br>имя файла<br>HTML-инструкция по созданию тем, кладётся в корень папки тем |
| guide.theme.marker | версия.txt | версия.txt | guide.rs:14<br>имя файла<br>служебный маркер версии инструкции внутри папки «инструкция» |
| guide.theme.bg_example | фон-пример.png | фон-пример.png | guide_files.rs:49<br>имя файла<br>картинка-пример фона в папке «инструкция» |

## 4. Android main screen and settings

### Главный экран (App.kt): навигация, каркас и поле ввода

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.ui.tab.download | Скачать | Download | App.kt:146 (вкладка навигации), 580 (заголовок экрана), 768 (кнопка)<br>Sentence case, коротко<br>Вкладка нижней навигации, заголовок экрана загрузок и главная кнопка старта |
| android.ui.tab.subs | Подписки | Subscriptions | App.kt:147 (вкладка навигации)<br>Sentence case, коротко<br>Вкладка нижней навигации |
| android.ui.tab.log | Журнал | Log | App.kt:148 (вкладка навигации), 1278 (заголовок экрана)<br>Sentence case, коротко<br>Вкладка нижней навигации и заголовок экрана системного лога |
| android.ui.tab.settings | Настройки | Settings | App.kt:149 (вкладка навигации)<br>Sentence case, коротко<br>Вкладка нижней навигации |
| android.ui.subtitle.active | Загрузок: ${active} | Downloads: ${active} | App.kt:581 (подпись заголовка)<br>Sentence case, коротко<br>Счётчик активных задач под заголовком, когда очередь не пуста |
| android.ui.subtitle.idle | Видео и музыка по ссылке | Download video and music by link | App.kt:581 (подпись заголовка)<br>Sentence case, коротко<br>Подзаголовок экрана, когда активных задач нет |
| android.ui.mode.video | Видео | Video | App.kt:598 (сегментированный чип), 942 (стадия в строке статуса)<br>Sentence case, ≤1–2 слова<br>Переключатель режима ввода; также название стадии «видео» в карточке |
| android.ui.mode.music | Музыка | Music | App.kt:598 (сегментированный чип)<br>Sentence case, ≤1–2 слова<br>Переключатель режима ввода |
| android.ui.placeholder.music | Вставь ссылку, плейлист или название трека | Paste a link, a playlist or a track name | App.kt:605 (плейсхолдер поля)<br>Sentence case, без ограничений<br>Подсказка в поле ввода в музыкальном режиме |
| android.ui.placeholder.video | Вставь ссылку на видео или плейлист | Paste a video or playlist link | App.kt:605 (плейсхолдер поля)<br>Sentence case, без ограничений<br>Подсказка в поле ввода в видео-режиме |
| android.ui.a11y.paste | Вставить | Paste | App.kt:616 (contentDescription кнопки)<br>Sentence case, коротко<br>Озвучивание кнопки вставки из буфера обмена |
| android.ui.preset.high | Высокий | High | App.kt:631 (чип пресета)<br>Sentence case, ≤1–2 слова<br>Музыкальный пресет по умолчанию в полосе качества |
| android.ui.preset.medium | Средний | Medium | App.kt:631 (чип пресета)<br>Sentence case, ≤1–2 слова<br>Быстрый музыкальный пресет без ожидания P2P |
| android.ui.preset.custom | Свой | Custom | App.kt:631 (чип пресета)<br>Sentence case, ≤1–2 слова<br>Свой порядок источников; показывается, когда настройка доступна |
| android.ui.height.max | Макс | Max | App.kt:651 (чип высоты видео)<br>Sentence case, ≤1–2 слова<br>Максимальное качество ролика в полосе высот |
| android.ui.preset.caption.high | Честный FLAC · быстрый поиск с резервом | Genuine FLAC · fast search with fallback | App.kt:908 (подпись под пресетами)<br>Sentence case, без ограничений<br>Описание пресета «Высокий» |
| android.ui.preset.caption.medium | Быстрый MP3/AAC/Opus без ожидания P2P | Quick MP3/AAC/Opus without waiting for P2P | App.kt:905 (подпись под пресетами)<br>Sentence case, без ограничений<br>Описание пресета «Средний» |
| android.ui.preset.caption.hires | Турнир 24-bit Hi-Res со всех FLAC-сетей | 24-bit Hi-Res shootout across all FLAC sources | App.kt:906 (подпись под пресетами)<br>Sentence case, без ограничений<br>Описание пресета «Hi-Res» |
| android.ui.preset.caption.custom | Свой порядок источников из настроек | Custom source order from settings | App.kt:907 (подпись под пресетами)<br>Sentence case, без ограничений<br>Описание пресета «Свой» |
| android.ui.disco.artist | Исполнитель | Artist | App.kt:529 (название в запросе дискографии)<br>Sentence case, коротко<br>Имя, подставляемое в лист выбора релизов при ссылке на исполнителя |

### Главный экран (App.kt): параметры музыки (раскрывающийся блок)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.ui.opts.format | Формат файла | File format | App.kt:661 (подпись секции)<br>Sentence case, коротко<br>Заголовок блока выбора формата аудиофайла |
| android.ui.format.auto | Авто | Auto | App.kt:916 (сегмент)<br>Sentence case, ≤1–2 слова<br>Автоматический выбор формата аудио |
| android.ui.opts.noflac | Если нет FLAC | If no FLAC | App.kt:673, 686 (подписи секций)<br>Sentence case, коротко<br>Заголовок блока поведения при отсутствии FLAC (для пресетов «medium» и остальных) |
| android.ui.opts.noflac.preset | как у пресета | Preset default | App.kt:676 (бейдж)<br>Sentence case, ≤1–2 слова<br>Маленькая плашка: в «Среднем» действие без FLAC задаётся пресетом и неактивно |
| android.ui.noflac.best | Лучший lossy | Best lossy | App.kt:687 (сегмент)<br>Sentence case, ≤1–2 слова<br>Искать лучший lossy-формат, если FLAC нет |
| android.ui.noflac.skip | Пропускать | Skip | App.kt:687 (сегмент)<br>Sentence case, ≤1–2 слова<br>Пропускать загрузку, если FLAC нет |
| android.ui.opts.folder | Структура папки | Folder layout | App.kt:691 (подпись секции)<br>Sentence case, коротко<br>Заголовок блока раскладки скачанных треков |
| android.ui.folder.playlist | Плейлист | Playlist | App.kt:694 (сегмент)<br>Sentence case, ≤1–2 слова<br>Папки как у плейлиста |
| android.ui.folder.artist_album | Артист/Альбом | Artist/album | App.kt:694 (сегмент)<br>Sentence case, ≤1–2 слова<br>Подпапки «исполнитель/альбом» |
| android.ui.folder.flat | В одну | Flat | App.kt:694 (сегмент)<br>Sentence case, ≤1–2 слова<br>Все файлы в одну папку |
| android.ui.opts.lrc | Тексты песен (.lrc) | Lyrics (.lrc) | App.kt:699 (переключатель)<br>Sentence case, коротко<br>Скачивать тексты песен в .lrc |
| android.ui.opts.split | Микс → отдельные треки | Mix → tracks | App.kt:704 (переключатель)<br>Sentence case, коротко<br>Разбивать микс на отдельные треки (музыка) |
| android.ui.split.hint | По главам или таймкодам в описании | Uses chapters or timestamps in the description | App.kt:705, 745 (подписи переключателя)<br>Sentence case, без ограничений<br>Пояснение к разбивке (и в музыке, и в видео) |
| android.ui.opts.verify | Проверка звука и спектра | Audio & spectrum verification | App.kt:710 (переключатель)<br>Sentence case, коротко<br>Анти-фейк: сверка звука и спектра |
| android.ui.opts.variants | Фиты, ремиксы и каверы | Feats, remixes & covers | App.kt:715 (переключатель)<br>Sentence case, коротко<br>Добавлять версии с feat/remix/cover |
| android.ui.variants.hint | Версии с feat/remix/cover не из запроса | Unrequested feat/remix/cover versions | App.kt:716 (подпись переключателя)<br>Sentence case, без ограничений<br>Пояснение к переключателю вариаций |
| android.ui.opts.uncensored | Оригинал без цензуры | Uncensored original | App.kt:721 (переключатель)<br>Sentence case, коротко<br>Предпочитать нецензурные версии треков |
| android.ui.uncensored.hint | Русские треки без запикиваний мата | Russian tracks without bleeped swearing | App.kt:722 (подпись переключателя)<br>Sentence case, без ограничений<br>Пояснение к переключателю цензуры |
| android.ui.opts.force | Скачивать заново | Re-download | App.kt:727, 753 (переключатель)<br>Sentence case, коротко<br>Игнорировать архив и перезаписывать файл (музыка и видео) |
| android.ui.force.hint | Игнорирует архив и перезаписывает файл | Ignores history and overwrites the file | App.kt:728, 754 (подписи переключателя)<br>Sentence case, без ограничений<br>Пояснение к переключателю принудительной загрузки |
| android.ui.draft.note | Действует на ссылки, добавленные сейчас | Applies to the links added now, not future links | App.kt:733 (подпись блока)<br>Sentence case, без ограничений<br>Черновик настроек музыки действует только на новые ссылки, глобальные настройки не меняет |

### Главный экран (App.kt): параметры видео и кнопки карточки ввода

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.ui.opts.fragment | Фрагмент — пусто, чтобы целиком | Clip — if blank, download the whole video | App.kt:738 (подпись секции)<br>Sentence case, без ограничений<br>Заголовок полей вырезки фрагмента видео |
| android.ui.fragment.from | С 1:30 | From 1:30 | App.kt:740 (плейсхолдер поля)<br>Sentence case, коротко<br>Поле начала фрагмента |
| android.ui.fragment.to | До 2:45 | To 2:45 | App.kt:741 (плейсхолдер поля)<br>Sentence case, коротко<br>Поле конца фрагмента |
| android.ui.opts.split.video | Микс или альбом → отдельные треки | Mix or album → tracks | App.kt:744 (переключатель)<br>Sentence case, коротко<br>Разбивать видео-миксы и альбомы на треки |
| android.ui.opts.preset | Пресет | Preset | App.kt:750 (строка настроек), 864 (заголовок листа выбора)<br>Sentence case, коротко<br>Выбор сохранённого пресета для видео |
| android.ui.preset.default | Обычные настройки | Default settings | App.kt:750 (значение строки), 865 (вариант листа)<br>Sentence case, коротко<br>Пункт «без пресета» |
| android.ui.btn.hide | Скрыть | Hide | App.kt:761 (кнопка)<br>Sentence case, коротко<br>Свернуть блок параметров |
| android.ui.btn.options | Параметры | Options | App.kt:761 (кнопка)<br>Sentence case, коротко<br>Развернуть блок параметров |
| android.ui.btn.to_pc | На пк | To PC | App.kt:764 (кнопка)<br>Sentence case, коротко<br>Отправить ссылки из поля на компьютер по LAN-мосту |
| android.ui.notice.allfiles | Нужен «Доступ ко всем файлам»: видео сохраняются в Download/Very Good Downloader и раскладываются по папкам. | «All files access» is required: videos are saved to Download/Very Good Downloader and organized into folders. | App.kt:775 (плашка-предупреждение)<br>Sentence case, без ограничений<br>Показывается, пока нет разрешения на все файлы |
| android.ui.notice.allow | Разрешить | Allow | App.kt:775 (кнопка плашки)<br>Sentence case, коротко<br>Открыть системную настройку доступа к файлам |
| android.ui.ready.waiting | Готовлю yt-dlp и ffmpeg — первый запуск занимает несколько секунд | Setting up yt-dlp and ffmpeg — first launch takes a few seconds | App.kt:783 (статус)<br>Sentence case, без ограничений<br>Первый запуск: распаковка ядра ещё идёт |
| android.ui.ready.failed | Не удалось подготовить yt-dlp: ${ready} | Couldn't set up yt-dlp: ${ready} | App.kt:786 (плашка ошибки)<br>Sentence case, без ограничений<br>Инструменты не удалось распаковать |
| android.ui.section.queue | Очередь | Queue | App.kt:791 (заголовок секции)<br>Sentence case, коротко<br>Заголовок списка загрузок |
| android.ui.queue.resume_all | Продолжить всё | Resume all | App.kt:793 (кнопка)<br>Sentence case, коротко<br>Возобновить все задачи на паузе |
| android.ui.queue.clear_done | Убрать готовые | Clear done | App.kt:798 (кнопка)<br>Sentence case, коротко<br>Очистить завершённые задачи из очереди |
| android.ui.empty.title | Здесь появятся загрузки | Your downloads will appear here | App.kt:807 (заголовок пустого состояния)<br>Sentence case, без ограничений<br>Экран, когда очередь пуста |
| android.ui.empty.body | Вставьте ссылку выше или в YouTube нажмите «Поделиться» → «VGD: скачать». | Paste a link above or tap «Share» → «VGD: Download» in YouTube. | App.kt:808 (подпись пустого состояния)<br>Sentence case, без ограничений<br>Подсказка под заголовком пустого состояния |
| android.ui.empty.hint_btn | Как скачивать в одно касание | One-tap downloads | App.kt:809 (кнопка)<br>Sentence case, коротко<br>Открывает диалог «Скачивать прямо из YouTube» |
| android.ui.snackbar.removed | Загрузка убрана из очереди | Download removed from the queue | App.kt:570 (Snackbar)<br>Sentence case, без ограничений<br>Смахнули карточку с очереди |
| android.ui.snackbar.undo | Отменить | Undo | App.kt:570 (кнопка Snackbar)<br>Sentence case, коротко<br>Вернуть карточку в очередь |
| android.ui.snackbar.file_missing | Файл перемещён или удалён | File moved or deleted | App.kt:845 (Snackbar)<br>Sentence case, без ограничений<br>Готовый файл не удалось открыть из карточки |
| android.ui.snackbar.subscribed | Подписка на «${name}»: новые релизы будут качаться сами | Subscribed to «${name}»: new releases will download automatically | App.kt:563 (Snackbar)<br>Sentence case, без ограничений<br>После подписки на исполнителя из листа дискографии |
| android.ui.list_hint | Порядок — перетащите карточку, удерживая её. Убрать — смахните влево. | Reorder — touch and hold a card, then drag it. Remove — swipe left. | App.kt:853 (подсказка под списком)<br>Sentence case, без ограничений<br>Показывается, когда в очереди больше одной задачи |

### Главный экран (App.kt): статусы карточек, меню и цепочка источников

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.ui.status.queued | В очереди | Queued | App.kt:940 (стадия), 964 (статус карточки)<br>Sentence case, коротко<br>Задача ждёт запуска |
| android.ui.status.info | Получаю сведения | Getting info | App.kt:941 (стадия)<br>Sentence case, коротко<br>Разбирается метаданные ролика |
| android.ui.status.audio | Звук | Audio | App.kt:943 (стадия)<br>Sentence case, коротко<br>Скачивается аудиодорожка |
| android.ui.status.merge | Склеиваю | Merging | App.kt:944 (стадия)<br>Sentence case, коротко<br>Склеивание видео и звука |
| android.ui.status.edit | Копия для монтажа | Editing copy | App.kt:945 (стадия)<br>Sentence case, коротко<br>Конвертация H.264-копии для редакторов |
| android.ui.status.subs | Субтитры | Subtitles | App.kt:946 (стадия)<br>Sentence case, коротко<br>Скачиваются субтитры |
| android.ui.status.wait | Жду связь | Reconnecting | App.kt:947 (стадия)<br>Sentence case, коротко<br>Источник временно недоступен |
| android.ui.status.done | Готово | Done | App.kt:948 (стадия), 968 (статус), 1114 (contentDescription иконки)<br>Sentence case, коротко<br>Загрузка успешно завершена |
| android.ui.status.error | Ошибка | Error | App.kt:949 (стадия)<br>Sentence case, коротко<br>Задача упала с ошибкой |
| android.ui.status.cancelled | Отменено | Canceled | App.kt:950 (стадия), 966 (статус)<br>Sentence case, коротко<br>Задача отменена |
| android.ui.status.paused | Пауза | Paused | App.kt:951 (стадия), 965 (статус), 795 (кнопка паузы всех), 1110 (contentDescription иконки), 1123 (пункт меню)<br>Sentence case, коротко<br>Пауза задачи или всех задач |
| android.ui.status.not_downloaded | Не скачалось | Failed | App.kt:967 (статус карточки)<br>Sentence case, коротко<br>Итог неудачной загрузки |
| android.ui.status.of | ${it[0]} из ${it[1]} | ${it[0]} of ${it[1]} | App.kt:956 (шаблон статуса)<br>Sentence case, без ограничений<br>Формат «2 из 72» для плейлистов в строке статуса |
| android.ui.cascade.title | Попытки источников | Source attempts | App.kt:1013 (заголовок листа)<br>Sentence case, без ограничений<br>Лист с цепочкой попыток источников музыки по нажатию на строку статуса |
| android.ui.cascade.failed | не вышло | Failed | App.kt:1022 (бейдж статуса попытки)<br>Sentence case, ≤1–2 слова<br>Попытка источника завершилась ошибкой |
| android.ui.cascade.skipped | пропущен | Skipped | App.kt:1023 (бейдж статуса попытки)<br>Sentence case, ≤1–2 слова<br>Источник пропущен в каскаде |
| android.ui.card.a11y.more | Ещё | More | App.kt:1119 (contentDescription кнопки)<br>Sentence case, коротко<br>Кнопка «⋮» меню карточки |
| android.ui.card.resume | Продолжить | Resume | App.kt:1111 (contentDescription иконки), 1124 (пункт меню)<br>Sentence case, коротко<br>Возобновить задачу на паузе |
| android.ui.card.a11y.retry | Повторить | Retry | App.kt:1112 (contentDescription иконки)<br>Sentence case, коротко<br>Повторить упавшую задачу |
| android.ui.card.menu.redownload | Скачать ещё раз | Re-download | App.kt:1125 (пункт меню)<br>Sentence case, коротко<br>Запустить загрузку заново |
| android.ui.card.menu.open | Открыть | Open | App.kt:1128 (пункт меню)<br>Sentence case, коротко<br>Открыть скачанный файл |
| android.ui.card.menu.folder | Перейти к папке | Open folder | App.kt:1132 (пункт меню)<br>Sentence case, коротко<br>Открыть папку с файлами загрузки |
| android.ui.card.menu.copy_link | Копировать ссылку | Copy link | App.kt:1137 (пункт меню)<br>Sentence case, коротко<br>Скопировать исходную ссылку в буфер |
| android.ui.card.clip.label | ссылка | Link | App.kt:1139 (метка ClipData)<br>Sentence case, коротко<br>Название скопированного текста в буфере обмена |
| android.ui.card.menu.remove_active | Отменить и убрать | Cancel and remove | App.kt:1142 (пункт меню)<br>Sentence case, коротко<br>Отменить идущую/ждущую задачу и убрать карточку |
| android.ui.card.menu.remove | Убрать | Remove | App.kt:1142 (пункт меню), 934 (contentDescription свайпа)<br>Sentence case, коротко<br>Убрать карточку из очереди |

### Главный экран (App.kt): обновление приложения

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.ui.update.dialog.title | Доступна версия ${ask.version} (${mb} МБ) | Version ${ask.version} available (${mb} MB) | App.kt:1166 (заголовок диалога)<br>Sentence case, без ограничений<br>Вопрос «Дождаться Wi-Fi?» при попытке скачать в лимитной сети |
| android.ui.update.dialog.text | Телефон сейчас в лимитной сети — мобильный интернет или точка доступа. Чтобы не потратить мобильный трафик, скачивание можно отложить до Wi-Fi. | You're on a metered network — mobile data or a hotspot. To save mobile data, wait for Wi-Fi. | App.kt:1168 (текст диалога)<br>Sentence case, без ограничений<br>Пояснение к диалогу экономии трафика |
| android.ui.update.wifi | Дождаться Wi-Fi | Wait for Wi-Fi | App.kt:1170 (кнопка диалога)<br>Sentence case, коротко<br>Отложить скачивание до Wi-Fi |
| android.ui.update.now | Скачать сейчас ($mb МБ) | Download now ($mb MB) | App.kt:1171 (кнопка диалога)<br>Sentence case, коротко<br>Всё же скачать в лимитной сети |
| android.ui.update.installing | Ставлю версию ${info?.version}… | Installing version ${info?.version}… | App.kt:1190 (статус плашки)<br>Sentence case, без ограничений<br>Установка скачанного APK |
| android.ui.update.need_permission | Разрешите установку обновлений в открывшейся настройке и вернитесь | Allow update installation in the settings that opened and come back | App.kt:1191 (статус плашки)<br>Sentence case, без ограничений<br>Требуется разрешение на установку |
| android.ui.update.found | Доступна версия ${info?.version} | Version ${info?.version} available | App.kt:1192 (статус плашки)<br>Sentence case, без ограничений<br>Найдено обновление в баннере |
| android.ui.update.progress | ${st.done / 1_048_576} из ${st.total / 1_048_576} МБ | ${st.done / 1_048_576} of ${st.total / 1_048_576} MB | App.kt:1212 (подпись прогресса)<br>Sentence case, без ограничений<br>Скачивание APK под баннером |
| android.ui.update.btn_update | Обновить | Update | App.kt:1220 (кнопка)<br>Sentence case, коротко<br>Начать скачивание обновления |
| android.ui.update.btn_later | Позже | Later | App.kt:1221 (кнопка)<br>Sentence case, коротко<br>Скрыть баннер до следующего раза |
| android.ui.update.btn_skip | Пропустить | Skip | App.kt:1222 (кнопка)<br>Sentence case, коротко<br>Не обновляться до этой версии |
| android.ui.update.btn_settings | Открыть настройку | Open settings | App.kt:1227 (кнопка)<br>Sentence case, коротко<br>Открыть системное разрешение на установку |
| android.ui.update.btn_retry | Ещё раз | Retry | App.kt:1229 (кнопка)<br>Sentence case, коротко<br>Повторить скачивание после ошибки |
| android.ui.update.btn_close | Закрыть | Close | App.kt:1230 (кнопка)<br>Sentence case, коротко<br>Скрыть баннер ошибки обновления |

### Главный экран (App.kt): диалог «из YouTube», журнал и записи журнала

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.ui.share_hint.title | Скачивать прямо из YouTube | Download right from YouTube | App.kt:1248 (заголовок диалога)<br>Sentence case, без ограничений<br>Диалог с инструкцией по пункту «Поделиться» |
| android.ui.share_hint.text | 1. В YouTube: «Поделиться» → «Ещё».\n2. Выберите «VGD: скачать» (или «VGD: звук» — только звук).\n3. Чтобы приложение всегда было сверху: в той же панели долго нажмите «VGD: скачать» → «Закрепить».\n\nВ короткий ряд самого YouTube (Telegram, Discord…) сторонние приложения не попадают — его составляет YouTube. | 1. In YouTube: «Share» → «More».\n2. Select «VGD: Download» (or «VGD: Audio» — audio only).\n3. To keep it at the top: in the same share sheet touch and hold «VGD: Download» → «Pin».\n\nThe short row (Telegram, Discord…) doesn't include third-party apps — YouTube picks those shortcuts. | App.kt:1251–1254 (текст диалога)<br>Sentence case, без ограничений<br>Пошаговая инструкция закрепления пункта «Поделиться» |
| android.ui.share_hint.ok | Понятно | Got it | App.kt:1257 (кнопка диалога)<br>Sentence case, коротко<br>Закрыть инструкцию |
| android.ui.log.share_chooser | Журнал Very Good Downloader | Very Good Downloader log | App.kt:1284 (заголовок окна отправки)<br>Sentence case, без ограничений<br>Заголовок chooser при отправке журнала |
| android.ui.log.a11y.send | Отправить журнал | Share log | App.kt:1285 (contentDescription кнопки)<br>Sentence case, коротко<br>Кнопка «поделиться журналом» на вкладке «Журнал» |
| android.ui.log.search | Поиск в журнале | Search log | App.kt:1296 (плейсхолдер поля)<br>Sentence case, без ограничений<br>Поиск по строкам журнала |
| android.ui.log.error_generic | Ошибка: ${e} | Error: ${e} | App.kt:206 (запись журнала)<br>Sentence case, без ограничений<br>Общая ошибка действия с очередью; видна на вкладке «Журнал» |
| android.ui.log.error_settings | Ошибка: настройки: ${it} | Error: Settings: ${it} | App.kt:263, Settings.kt:1466 (запись журнала)<br>Sentence case, без ограничений<br>Не удалось сохранить или перечитать настройки |
| android.ui.log.lan_not_setup | Мост с пк: не настроен — подключите пк в настройках | PC bridge: Not set up — connect a PC in settings | App.kt:290 (запись журнала)<br>Sentence case, без ограничений<br>Попытка «На пк» без спаренного компьютера |
| android.ui.log.lan_sent | Мост с пк: ссылка отправлена на ${base} | PC bridge: Link sent to ${base} | App.kt:296 (запись журнала)<br>Sentence case, без ограничений<br>Ссылка успешно ушла на пк |
| android.ui.log.lan_error | Мост с пк: ${err} | PC bridge: ${err} | App.kt:296 (запись журнала)<br>Sentence case, без ограничений<br>Ошибка отправки ссылки на пк |

### Настройки (Settings.kt): каркас, поиск и категории

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.title | Настройки | Settings | Settings.kt:307 (заголовок экрана)<br>Sentence case, коротко<br>Заголовок экрана настроек |
| android.settings.search.placeholder | Поиск по настройкам | Search settings | Settings.kt:318 (плейсхолдер поля)<br>Sentence case, без ограничений<br>Поле фильтрации пунктов настроек |
| android.settings.search.clear | Очистить | Clear | Settings.kt:321 (contentDescription кнопки)<br>Sentence case, коротко<br>Сброс поискового запроса |
| android.settings.chip.all | Все | All | Settings.kt:330 (чип категории)<br>Sentence case, ≤1–2 слова<br>Фильтр «показать все пункты» |
| android.settings.chip.save | Сохранение | Saving | Settings.kt:330 (чип категории), 340 (заголовок секции)<br>Sentence case, ≤1–2 слова<br>Категория и заголовок секции сохранения |
| android.settings.chip.video | Видео | Video | Settings.kt:330 (чип категории), 351 (заголовок секции)<br>Sentence case, ≤1–2 слова<br>Категория и заголовок секции видео |
| android.settings.chip.music | Музыка | Music | Settings.kt:330 (чип категории)<br>Sentence case, ≤1–2 слова<br>Категория настроек музыки |
| android.settings.chip.accounts | Аккаунты | Accounts | Settings.kt:330 (чип категории), 399 (заголовок секции)<br>Sentence case, ≤1–2 слова<br>Категория и заголовок секции аккаунтов |
| android.settings.chip.system | Система | System | Settings.kt:330 (чип категории)<br>Sentence case, ≤1–2 слова<br>Категория системных настроек |
| android.settings.loading | Загружаю… | Loading… | Settings.kt:336 (статус)<br>Sentence case, без ограничений<br>Пока settings.json ещё читается |

### Настройки: секция «Сохранение»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.save.folder | Папка | Folder | Settings.kt:341 (пункт)<br>Sentence case, коротко<br>Выбор папки загрузок (значение — путь) |
| android.settings.save.playlist | Плейлисты и каналы целиком | Full playlists and channels | Settings.kt:342 (переключатель)<br>Sentence case, коротко<br>Скачивать плейлисты и каналы полностью |
| android.settings.save.sort | Раскладывать по папкам | Sort into folders | Settings.kt:343 (переключатель)<br>Sentence case, коротко<br>Раскладывать файлы по темам/каналам |
| android.settings.save.sort.value | Тема / Канал | Category / channel | Settings.kt:343 (значение переключателя)<br>Sentence case, коротко<br>Схема раскладки на переключателе |
| android.settings.save.sort_folder | Разложить папку | Organize folder | Settings.kt:344 (пункт), 1773 (кнопка диалога)<br>Sentence case, коротко<br>Разовая раскладка уже скачанных файлов |
| android.settings.save.sort_folder.hint | По «Тема / Канал» — сначала покажу план | By «Category / channel» — preview the moves first | Settings.kt:344 (подпись пункта)<br>Sentence case, без ограничений<br>Пояснение к пункту раскладки |
| android.settings.save.topics | Категории | Categories | Settings.kt:345 (пункт), 1789 (заголовок диалога)<br>Sentence case, коротко<br>Редактор ключевых слов тем |
| android.settings.save.topics.hint | Ключевые слова тем | Category keywords | Settings.kt:345 (подпись пункта)<br>Sentence case, коротко<br>Пояснение к пункту категорий |
| android.settings.save.source_log | Файл «_откуда скачано.txt» | «_откуда скачано.txt» report | Settings.kt:346 (переключатель)<br>Sentence case, коротко<br>Писать ссылки источника рядом с файлами |
| android.settings.save.source_log.hint | Ссылки рядом с файлами | Save source links alongside files | Settings.kt:346 (подпись переключателя)<br>Sentence case, без ограничений<br>Пояснение к файлу «откуда скачано» |

### Настройки: секция «Видео»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.video.footer | H.264 MP4 + AAC для After Effects и Premiere: VP9, AV1 и Opus они не открывают. ProRes на телефоне не делаем — медленно, телефон греется. | H.264 MP4 + AAC for After Effects and Premiere: They can't open VP9, AV1 or Opus. ProRes isn't available on mobile — it's slow, and it heats up the phone. | Settings.kt:351 (пояснение секции)<br>Sentence case, без ограничений<br>Сноска про форматы для монтажа |
| android.settings.video.quality | Качество видео | Video quality | Settings.kt:352 (пункт), 644 (заголовок листа)<br>Sentence case, коротко<br>Выбор максимальной высоты ролика |
| android.settings.height.max | Максимальное | Max | Settings.kt:207 (значение пункта и вариант листа)<br>Sentence case, коротко<br>Вариант «лучшее из доступного» в выборе качества |
| android.settings.video.fps | Кадров в секунду | Frame rate | Settings.kt:356 (строка настроек)<br>Sentence case, коротко<br>Ограничение частоты кадров |
| android.settings.video.fps.hint | Если такой частоты нет — пересчёт | Re-encode if unavailable — to this frame rate | Settings.kt:356 (подпись строки)<br>Sentence case, без ограничений<br>Пояснение к ограничению fps |
| android.settings.video.fps.max | Макс. | Max. | Settings.kt:358 (сегмент)<br>Sentence case, ≤1–2 слова<br>Не ограничивать частоту кадров |
| android.settings.video.h264 | Копия H.264 | H.264 copy | Settings.kt:365 (переключатель)<br>Sentence case, коротко<br>Дополнительная H.264-копия для монтажа |
| android.settings.video.replace | Вместо оригинала | Replace original | Settings.kt:366 (переключатель)<br>Sentence case, коротко<br>Заменить оригинал H.264-копией |
| android.settings.video.replace.hint | MKV не остаётся | Don't keep the MKV | Settings.kt:366 (подпись переключателя)<br>Sentence case, коротко<br>Оригинал в MKV удаляется |
| android.settings.video.subs | Субтитры | Subtitles | Settings.kt:367 (переключатель)<br>Sentence case, коротко<br>Скачивать субтитры (значение — языки) |
| android.settings.video.thumbnail | Обложка рядом с видео | Save thumbnail next to video | Settings.kt:368 (переключатель)<br>Sentence case, коротко<br>Сохранять обложку ролика |
| android.settings.video.sponsorblock | Вырезать спонсорские вставки | Cut sponsored segments | Settings.kt:369 (переключатель)<br>Sentence case, коротко<br>Вырезать рекламные вставки через SponsorBlock |
| android.settings.video.chapters | Разбивать по главам | Split by chapter | Settings.kt:370 (переключатель)<br>Sentence case, коротко<br>Отдельные файлы по главам ролика |

### Настройки: секция «Музыка и источники»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.music.footer.custom | Свой порядок — истина в последней инстанции: источники используются строго сверху вниз, выключенные пропускаются, аккаунты и P2P автоматически не поднимаются. | Custom order takes precedence — sources are tried from top to bottom: Disabled sources are skipped, signed-in accounts stay put, and P2P doesn't move up automatically. | Settings.kt:376 (пояснение секции)<br>Sentence case, без ограничений<br>Сноска при включённом своём порядке источников |
| android.settings.music.footer.auto | В автоматическом режиме сервисы с входом идут первыми; Soulseek и трекеры поднимаются для «Как есть» и FLAC. | In auto mode signed-in services go first; Soulseek and trackers move up for «As is» and FLAC. | Settings.kt:378 (пояснение секции)<br>Sentence case, без ограничений<br>Сноска при автоматическом порядке |
| android.settings.music.title | Музыка и источники | Music and sources | Settings.kt:380 (заголовок секции)<br>Sentence case, коротко<br>Заголовок секции музыки |
| android.settings.music.format | Формат | Format | Settings.kt:381 (пункт)<br>Sentence case, коротко<br>Выбор формата аудиофайла |
| android.settings.music.format.value | Как есть | As is | Settings.kt:208 (название формата), 381 (значение по умолчанию)<br>Sentence case, коротко<br>Формат «без перекодирования» |
| android.settings.music.numbers | Номер трека в имени файла | Track number in filename | Settings.kt:385 (переключатель)<br>Sentence case, коротко<br>Добавлять номер трека к имени |
| android.settings.music.lyrics | Тексты песен | Lyrics | Settings.kt:386 (переключатель)<br>Sentence case, коротко<br>Скачивать тексты песен |
| android.settings.music.lyrics.hint | LRCLIB, с таймингом — .lrc рядом | LRCLIB, synced lyrics — save a .lrc alongside the file | Settings.kt:386 (подпись переключателя)<br>Sentence case, без ограничений<br>Источник текстов и формат |
| android.settings.music.replace | Искать замену недоступным | Find replacements | Settings.kt:387 (переключатель)<br>Sentence case, коротко<br>Искать недоступный трек в других сервисах |
| android.settings.music.replace.hint | На YouTube Music, SoundCloud и других | On YouTube Music, SoundCloud and other services | Settings.kt:387 (подпись переключателя)<br>Sentence case, без ограничений<br>Где ищется замена |
| android.settings.music.replace_dir | Замены — в отдельную папку | Replacements — separate folder | Settings.kt:388 (переключатель)<br>Sentence case, коротко<br>Класть замены в отдельную папку |
| android.settings.music.replace_dir.hint | «_из других мест» | «_из других мест» | Settings.kt:388 (подпись переключателя)<br>Sentence case, коротко<br>Название папки для замен |
| android.settings.music.verify | Проверять замену по звуку | Verify replacement audio | Settings.kt:389 (переключатель)<br>Sentence case, коротко<br>Сверять замену с оригиналом по звуку |
| android.settings.music.verify.hint | Сравнение с образцом Deezer | Compare with the Deezer reference | Settings.kt:389 (подпись переключателя)<br>Sentence case, без ограничений<br>Как проверяется замена |
| android.settings.music.antifake | Отсеивать фейковый FLAC | Reject fake lossless | Settings.kt:390 (переключатель)<br>Sentence case, коротко<br>Анти-фейк проверка lossless |
| android.settings.music.antifake.hint | Проверка спектра против апскейла из MP3 | Spectrum check for audio upscaled from MP3 | Settings.kt:390 (подпись переключателя)<br>Sentence case, без ограничений<br>Пояснение к анти-фейку |
| android.settings.source.yandex | Яндекс Музыка | Yandex Music | Settings.kt:213 (название источника), 413 (пункт аккаунта), 1129 (заголовок диалога входа)<br>Sentence case, коротко<br>Название сервиса в порядке источников, аккаунтах и диалоге входа |
| android.settings.source.trackers | Трекеры | Trackers | Settings.kt:219 (название источника)<br>Sentence case, коротко<br>Источник BitTorrent-трекеров |
| android.settings.source.zvuk | Звук | Zvuk | Settings.kt:225 (источник), 236 (карточка сервиса в списке)<br>Sentence case, коротко<br>Название сервиса «Звук» |
| android.settings.source.hitmoz | Hitmoz (MP3) — из коробки / только lossy | Hitmoz (MP3) — ready to use / lossy only | Settings.kt:227 (название источника)<br>Sentence case, коротко<br>Источник MP3 без входа |
| android.settings.listonly.spotify | Плейлисты и «Любимые треки» — ссылкой «Поделиться» | Playlists and «Liked songs» — use the «Share» link | Settings.kt:232 (подпись карточки сервиса)<br>Sentence case, без ограничений<br>Что даёт Spotify в режиме «только списки» |
| android.settings.listonly.deezer | Плейлисты и альбомы — ссылкой «Поделиться» | Playlists and albums — use the «Share» link | Settings.kt:233 (подпись карточки сервиса)<br>Sentence case, без ограничений<br>Что даёт Deezer |
| android.settings.listonly.tidal | Треки и альбомы — ссылкой «Поделиться» | Tracks and albums — use the «Share» link | Settings.kt:234 (подпись карточки сервиса)<br>Sentence case, без ограничений<br>Что даёт Tidal |
| android.settings.listonly.qobuz | Введите «исполнитель — название» или передайте список расширением | Enter «artist — title» or send a list from the extension | Settings.kt:235 (подпись карточки сервиса)<br>Sentence case, без ограничений<br>Что даёт Qobuz |
| android.settings.listonly.zvuk | Свой токен (Настройки → Аккаунты) — FLAC и плейлисты по ссылке | Your token (Settings → Accounts) — FLAC and playlists by link | Settings.kt:236 (подпись карточки сервиса)<br>Sentence case, без ограничений<br>Что даёт «Звук» |
| android.settings.listonly.splice | Название, BPM и тональность сэмпла; сами сэмплы — только в приложении Splice | Sample name, BPM and key; audio — only in the Splice app | Settings.kt:237 (подпись карточки сервиса)<br>Sentence case, без ограничений<br>Что даёт Splice |

### Настройки: секция «Аккаунты»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.accounts.footer.custom | При своём порядке приоритет задаёт только список источников. Пароли программа не видит: вход — на страницах самих сервисов. | With a custom order only the source list sets priority. The app never sees your passwords: You're signing in to the services directly — on their own pages. | Settings.kt:395 (пояснение секции)<br>Sentence case, без ограничений<br>Сноска при включённом своём порядке |
| android.settings.accounts.footer.auto | Где вы вошли — оттуда звук берётся первым и в лучшем качестве (при формате «Как есть»). Пароли программа не видит: вход — на страницах самих сервисов. | Signed-in services are tried first — at the best quality available (when the format is «As is»). The app never sees your passwords: You're signing in to the services directly — on their own pages. | Settings.kt:397 (пояснение секции)<br>Sentence case, без ограничений<br>Сноска при автоматическом порядке |
| android.settings.accounts.guide | ? Какие аккаунты нужны | ? Which accounts do I need | Settings.kt:402 (кнопка)<br>Sentence case, коротко<br>Открывает шпаргалку по источникам |
| android.settings.state.logged_in | Вход выполнен | Signed in | Settings.kt:407, 414, 426 (значения пунктов)<br>Sentence case, коротко<br>Аккаунт подключён (VK, Яндекс, YouTube) |
| android.settings.state.sign_in | Войти | Sign in | Settings.kt:407, 436, 446 (значения пунктов)<br>Sentence case, коротко<br>Предложение войти (VK, SoundCloud, Bandcamp) |
| android.settings.vk.subtitle | Быстрый вход через VK ID или по паролю | Quick sign-in with VK ID or your password | Settings.kt:408 (подпись пункта VK)<br>Sentence case, без ограничений<br>Способы входа в VK |
| android.settings.yandex.sign_in | Войти в Яндекс | Yandex sign-in | Settings.kt:414 (значение пункта)<br>Sentence case, коротко<br>Не вошли в Яндекс Музыку |
| android.settings.yandex.state.on | Звук прямо с Яндекса и поиск замены | Direct audio and replacement search on Yandex | Settings.kt:415 (подпись пункта при входе)<br>Sentence case, без ограничений<br>Что даёт вход в Яндекс |
| android.settings.yandex.state.off | Код устройства: пароль программа не видит | Device code: The app never sees your password | Settings.kt:415 (подпись пункта без входа)<br>Sentence case, без ограничений<br>Как устроен вход в Яндекс |
| android.settings.yandex.direct | Звук прямо с Яндекса | Direct Yandex audio | Settings.kt:422 (переключатель)<br>Sentence case, коротко<br>Брать звук напрямую у Яндекса |
| android.settings.yandex.direct.hint | FLAC и поиск замены там | FLAC and replacement search on Yandex | Settings.kt:422 (подпись переключателя)<br>Sentence case, без ограничений<br>Что даёт прямой доступ |
| android.settings.yt.title | YouTube и YouTube Music | YouTube and YouTube Music | Settings.kt:425 (пункт)<br>Sentence case, коротко<br>Аккаунт YouTube |
| android.settings.state.cookies | Куки есть | Cookies set | Settings.kt:426 (значение пункта)<br>Sentence case, коротко<br>Файл cookies загружен, но вход не подтверждён |
| android.settings.state.no_login | Без входа | Signed out | Settings.kt:426 (значение пункта)<br>Sentence case, коротко<br>Аккаунт YouTube не подключён |
| android.settings.yt.subtitle | Premium — AAC 256 в музыке; 18+ и закрытые видео | Premium — AAC 256 for music; access to 18+ and private videos | Settings.kt:427 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт вход в YouTube |
| android.settings.ytm.acc | Музыка от аккаунта YouTube | YouTube account for music | Settings.kt:432 (переключатель)<br>Sentence case, коротко<br>Искать музыку от аккаунта YouTube |
| android.settings.ytm.acc.hint | С Premium — AAC 256 kbps, поиск там первым | With Premium — AAC 256 kbps, search here first | Settings.kt:432 (подпись переключателя)<br>Sentence case, без ограничений<br>Что даёт аккаунт для музыки |
| android.settings.state.sign_out | Выйти | Sign out | Settings.kt:436, 446 (значения пунктов)<br>Sentence case, коротко<br>Кнопка выхода (SoundCloud, Bandcamp) |
| android.settings.sc.subtitle | Go+ — AAC 256 и полные треки Go+ | Go+ — AAC 256 and full Go+ tracks | Settings.kt:437 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт вход в SoundCloud |
| android.settings.sc.acc | Музыка от аккаунта SoundCloud | SoundCloud account for music | Settings.kt:442 (переключатель)<br>Sentence case, коротко<br>Искать музыку от аккаунта SoundCloud |
| android.settings.sc.acc.hint | Поиск там первым | Search here first | Settings.kt:442 (подпись переключателя)<br>Sentence case, без ограничений<br>Приоритет поиска в SoundCloud |
| android.settings.bc.subtitle | Прямой FLAC бесплатных ($0) и купленных релизов | Direct FLAC from free ($0) and purchased releases | Settings.kt:447 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт вход в Bandcamp |
| android.settings.slsk.state.on | Настроен | Set up | Settings.kt:453 (значение пункта)<br>Sentence case, коротко<br>Soulseek: логин и пароль заданы |
| android.settings.slsk.state.off | Нужен вход | Sign-in needed | Settings.kt:453 (значение пункта)<br>Sentence case, коротко<br>Soulseek не настроен |
| android.settings.slsk.subtitle | P2P: отдельные FLAC-треки; magnet работает и без входа | P2P: individual FLAC tracks; magnet links work without signing in | Settings.kt:454 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт Soulseek |
| android.settings.state.set | Задан | Set | Settings.kt:460, 485, 492, 516 (значения пунктов)<br>Sentence case, коротко<br>Токен/адрес задан (Deezer ARL, Звук, SOCKS, Torznab) |
| android.settings.state.unset | Не задан | Not set | Settings.kt:460, 485, 516 (значения пунктов)<br>Sentence case, коротко<br>Токен/адрес не задан |
| android.settings.arl.subtitle | Токен своего аккаунта: FLAC вместо MP3 320 | Your account token: FLAC instead of MP3 320 | Settings.kt:461 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт ARL Deezer |
| android.settings.state.set_f | Задана | Set | Settings.kt:467 (значение пункта)<br>Sentence case, коротко<br>Cookie NetEase задана |
| android.settings.state.unset_f | Не задана | Not set | Settings.kt:467 (значение пункта)<br>Sentence case, коротко<br>Cookie NetEase не задана |
| android.settings.netease.subtitle | Необязательная VIP-cookie: резерв после пула публичных шлюзов | Optional VIP cookie: fallback after the public gateway pool | Settings.kt:468 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт MUSIC_U NetEase |
| android.settings.khi.state.ready | Активен | Active | Settings.kt:475 (значение пункта)<br>Sentence case, коротко<br>Проверка Cloudflare khinsider пройдена |
| android.settings.khi.state.expired | Нужно обновить | Update needed | Settings.kt:476 (значение пункта)<br>Sentence case, коротко<br>Проверка Cloudflare устарела |
| android.settings.khi.state.none | Не пройдена | Unverified | Settings.kt:477 (значение пункта)<br>Sentence case, коротко<br>Проверка Cloudflare не проходилась |
| android.settings.khi.subtitle | Осты игр: FLAC/MP3 с khinsider.com — после проверки Cloudflare в окне входа | Game soundtracks: FLAC/MP3 from khinsider.com — complete the Cloudflare check in the sign-in window first | Settings.kt:479 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт KHInsider (текст с опечаткой «Осты» сохранён как в исходнике) |
| android.settings.zvuk.title | Звук (токен) | Zvuk (token) | Settings.kt:484 (пункт), 704 (заголовок диалога)<br>Sentence case, коротко<br>Токен сервиса «Звук» |
| android.settings.zvuk.subtitle | x-auth-token своего аккаунта: прямой FLAC без DRM | Your account's x-auth-token: direct FLAC without DRM | Settings.kt:486 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт токен «Звука» |
| android.settings.p2p_socks.title | P2P через SOCKS | P2P over SOCKS | Settings.kt:491 (пункт), 1249 (заголовок диалога)<br>Sentence case, коротко<br>Прокси для P2P-движка |
| android.settings.state.direct | Напрямую | Direct | Settings.kt:492 (значение пункта), 507 (сегмент)<br>Sentence case, коротко<br>Без прокси / сегмент режима прокси |
| android.settings.p2p_socks.subtitle | Прокси для P2P: обходит резку peer-протокола провайдером | Proxy for P2P: Keeps your ISP from blocking peer traffic | Settings.kt:493 (подпись пункта)<br>Sentence case, без ограничений<br>Зачем прокси для P2P |
| android.settings.proxy.title | Прокси для сервисов | Proxy for services | Settings.kt:501 (строка настроек)<br>Sentence case, коротко<br>Режим прокси для веб-сервисов |
| android.settings.proxy.subtitle | YouTube — через прокси; Soulseek-пиеры и российские сервисы — напрямую | YouTube — via proxy; Soulseek peers and Russian services — direct | Settings.kt:502 (подпись строки)<br>Sentence case, без ограничений<br>Селективный режим прокси по умолчанию |
| android.settings.proxy.auto | Авто по доменам | By domain | Settings.kt:507 (сегмент)<br>Sentence case, ≤1–2 слова<br>Прокси только для нужных доменов |
| android.settings.proxy.global | Весь трафик | All traffic | Settings.kt:507 (сегмент)<br>Sentence case, ≤1–2 слова<br>Весь трафик через прокси |
| android.settings.torznab.subtitle | Поиск FLAC на приватных трекерах через Prowlarr или Jackett | Find FLAC on private trackers through Prowlarr or Jackett | Settings.kt:517 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт Torznab |
| android.settings.dht.title | Искать в DHT (Bitsearch) | Search DHT (Bitsearch) | Settings.kt:522 (переключатель)<br>Sentence case, коротко<br>Fallback-поиск в DHT |
| android.settings.dht.hint | Тихий fallback после трекеров: медленнее, ошибки — пусто | Background fallback after trackers: Slower search, failures are silent — no results on error | Settings.kt:524 (подпись переключателя)<br>Sentence case, без ограничений<br>Как работает DHT-fallback |
| android.settings.lan.title | Компьютер по сети | PC bridge | Settings.kt:529 (пункт), 1366 (заголовок диалога без пары)<br>Sentence case, коротко<br>Настройка QR-моста с ПК |
| android.settings.lan.default_name | пк | PC | Settings.kt:532, 1366 (значение по умолчанию имени)<br>Sentence case, коротко<br>Подпись компьютера, если имя не задано |
| android.settings.lan.connect | Подключить | Connect | Settings.kt:533 (значение пункта)<br>Sentence case, коротко<br>Пк ещё не спарен |
| android.settings.lan.subtitle | «Скачать на пк» из «Поделиться» и куки аккаунтов пк — по Wi-Fi, после QR | «Download to PC» from «Share» and PC account cookies — over Wi-Fi, after QR pairing | Settings.kt:535 (подпись пункта)<br>Sentence case, без ограничений<br>Что даёт мост с ПК |

### Настройки: «Только списки треков», «Оформление» и «Телефон»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.listonly.footer | Звук этих сервисов защищён — программа находит тот же трек в источниках выше. Поделитесь плейлистом или треком, и названия возьмутся автоматически. | These services protect their audio — the app finds the same tracks on the sources above. Share a playlist or track, and the titles are picked up automatically. | Settings.kt:543 (пояснение секции)<br>Sentence case, без ограничений<br>Сноска к списку сервисов «только списки» |
| android.settings.listonly.title | Только списки треков (Spotify, Deezer и др.) | Tracklists only (Spotify, Deezer etc.) | Settings.kt:547 (заголовок раскрытой карточки)<br>Sentence case, коротко<br>Раскрывающийся список защищённых сервисов |
| android.settings.a11y.collapse | Свернуть | Collapse | Settings.kt:552 (contentDescription кнопки)<br>Sentence case, коротко<br>Свернуть список сервисов |
| android.settings.a11y.expand | Развернуть | Expand | Settings.kt:552 (contentDescription кнопки)<br>Sentence case, коротко<br>Развернуть список сервисов |
| android.settings.colors.wallpaper | Из обоев | From wallpaper | Settings.kt:567 (значение пункта), 768 (вариант листа)<br>Sentence case, коротко<br>Material You-палитра из обоев |
| android.settings.colors.theme_pc | Тема с ПК | PC theme | Settings.kt:568 (значение пункта), 769 (подпись варианта листа)<br>Sentence case, коротко<br>Палитра, принятая с пк по мосту |
| android.settings.colors.auto | Как в стиле | Match style | Settings.kt:569 (значение пункта), 767 (вариант листа)<br>Sentence case, коротко<br>Палитра следует за стилем интерфейса |
| android.settings.look.title | Оформление | Appearance | Settings.kt:571 (заголовок секции)<br>Sentence case, коротко<br>Секция стиля и цветов |
| android.settings.look.style | Стиль | Style | Settings.kt:573 (пункт), 757 (заголовок листа)<br>Sentence case, коротко<br>Выбор стиля интерфейса |
| android.settings.look.style.brand | По марке (${Style.label(Style.brandStyle())}) | Match phone brand (${Style.label(Style.brandStyle())}) | Settings.kt:574 (значение пункта)<br>Sentence case, коротко<br>Автоматический стиль под марку телефона |
| android.settings.look.colors | Цвета | Colors | Settings.kt:578 (пункт), 765 (заголовок листа)<br>Sentence case, коротко<br>Выбор палитры |
| android.settings.phone.title | Телефон | Phone | Settings.kt:582 (заголовок секции)<br>Sentence case, коротко<br>Секция системных настроек телефона |
| android.settings.phone.battery | Не оптимизировать батарею | Disable battery optimization | Settings.kt:584 (пункт)<br>Sentence case, коротко<br>Исключить приложение из оптимизации батареи |
| android.settings.state.done | Готово | Done | Settings.kt:585 (значение пункта)<br>Sentence case, коротко<br>Оптимизация уже отключена |
| android.settings.phone.battery.on | Система не остановит долгие загрузки | Android won't stop long downloads | Settings.kt:586 (подпись пункта)<br>Sentence case, без ограничений<br>Оптимизация отключена |
| android.settings.phone.battery.off | Чтобы система не останавливала долгие загрузки | Keeps Android from stopping long downloads | Settings.kt:586 (подпись пункта)<br>Sentence case, без ограничений<br>Зачем отключать оптимизацию |

### Настройки: секции «Обновления» и «yt-dlp»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.updates.title | Обновления | Updates | Settings.kt:595 (заголовок секции)<br>Sentence case, коротко<br>Секция обновлений приложения |
| android.settings.updates.footer | С GitHub (общий релиз с ПК), файл сверяется по SHA-256. Ставится поверх, если APK подписан тем же ключом. | From GitHub (same release as PC), verified with SHA-256. To install over the current version, the APK must use the same signing key. | Settings.kt:595 (пояснение секции)<br>Sentence case, без ограничений<br>Как устроено обновление |
| android.settings.updates.check | Проверить обновления | Check for updates | Settings.kt:597 (пункт)<br>Sentence case, коротко<br>Ручная проверка обновления |
| android.settings.state.checking | Проверяю… | Checking… | Settings.kt:599, 624, 1328 (значения пунктов и кнопки)<br>Sentence case, коротко<br>Идёт проверка (обновления, yt-dlp, Torznab) |
| android.settings.state.latest | Последняя версия | Current | Settings.kt:600 (значение пункта)<br>Sentence case, коротко<br>Обновление не требуется |
| android.settings.state.found | Есть ${u.info.version} | ${u.info.version} available | Settings.kt:601 (значение пункта)<br>Sentence case, коротко<br>Найдено обновление |
| android.settings.state.downloading | Скачиваю… | Downloading… | Settings.kt:602 (значение пункта)<br>Sentence case, коротко<br>Обновление скачивается |
| android.settings.state.error | Ошибка | Error | Settings.kt:603 (значение пункта)<br>Sentence case, коротко<br>Проверка/скачивание не удалось |
| android.settings.state.version | Версия ${env.appVersion} | Version ${env.appVersion} | Settings.kt:604 (значение пункта)<br>Sentence case, коротко<br>Текущая версия приложения |
| android.settings.updates.auto | Проверять автоматически | Check automatically | Settings.kt:610 (переключатель)<br>Sentence case, коротко<br>Автопроверка обновлений |
| android.settings.updates.auto.hint | Раз в 6 часов | Every 6 hours | Settings.kt:610 (подпись переключателя)<br>Sentence case, коротко<br>Интервал автопроверки |
| android.settings.updates.beta | Бета-версии | Beta releases | Settings.kt:611 (переключатель)<br>Sentence case, коротко<br>Предварительные выпуски |
| android.settings.updates.beta.hint | Предлагать предварительные выпуски | Include preview releases | Settings.kt:611 (подпись переключателя)<br>Sentence case, без ограничений<br>Пояснение к бета-версиям |
| android.settings.updates.saver | Экономия мобильного трафика | Save mobile data | Settings.kt:613 (переключатель)<br>Sentence case, коротко<br>Не качать обновления по мобильной сети |
| android.settings.updates.saver.hint | Обновления не качаются по мобильному интернету и точке доступа — откладываются до Wi-Fi | Skip updates on mobile data and hotspots — wait for Wi-Fi | Settings.kt:615 (подпись переключателя)<br>Sentence case, без ограничений<br>Пояснение к экономии трафика |
| android.settings.ytdlp.footer | YouTube регулярно ломает старые версии yt-dlp — если видео перестали качаться, обновите. | YouTube regularly breaks older yt-dlp versions — if videos stop downloading, update yt-dlp. | Settings.kt:622 (пояснение секции)<br>Sentence case, без ограничений<br>Сноска к блоку yt-dlp |
| android.settings.ytdlp.updating | Обновляю… | Updating… | Settings.kt:623 (название пункта)<br>Sentence case, коротко<br>Идёт обновление yt-dlp |
| android.settings.ytdlp.update | Обновить yt-dlp | Update yt-dlp | Settings.kt:623 (название пункта)<br>Sentence case, коротко<br>Обновить движок yt-dlp (значение — версия) |
| android.settings.ytdlp.check | Проверка | Run check | Settings.kt:624 (название пункта)<br>Sentence case, коротко<br>Диагностика загрузки |
| android.settings.ytdlp.check.hint | yt-dlp, ffmpeg, форматы YouTube — результат в «Журнале» | yt-dlp, ffmpeg, YouTube formats — results in «Log» | Settings.kt:624 (подпись пункта)<br>Sentence case, без ограничений<br>Что проверяется и где результат |

### Настройки: листы выбора и карточка «Свой порядок источников»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.height.note | Лучшее, что есть у ролика | Best quality, as provided by the source | Settings.kt:645 (подпись варианта листа)<br>Sentence case, без ограничений<br>Пояснение к варианту «Максимальное» качества видео |
| android.settings.music.sheet.title | Формат музыки | Audio format | Settings.kt:651 (заголовок листа)<br>Sentence case, коротко<br>Лист выбора формата аудио |
| android.settings.music.best.note | Без перекодирования (обычно Opus или M4A) | No re-encoding (usually Opus or M4A) | Settings.kt:654 (подпись варианта)<br>Sentence case, без ограничений<br>Пояснение к формату «Как есть» |
| android.settings.music.flac.note | Только из lossless-источников; lossy остаётся в исходном формате без пережатия | Lossless sources only; lossy files keep their original format without re-encoding | Settings.kt:655 (подпись варианта)<br>Sentence case, без ограничений<br>Пояснение к формату FLAC |
| android.settings.netease.hint | необязательная VIP-cookie NetEase Cloud Music: резерв после пула публичных шлюзов — с ней NetEase отдаёт FLAC, который шлюзы недодали | Optional VIP cookie for NetEase Cloud Music: fallback after the public gateway pool — NetEase may provide FLAC, even when the gateways don't | Settings.kt:691 (подсказка диалога токена)<br>Sentence case, без ограничений<br>Пояснение к полю MUSIC_U (текст с маленькой буквы сохранён как в исходнике) |
| android.settings.zvuk.hint | x-auth-token своего аккаунта: без него источник «Звук» пропускается, с ним — прямой FLAC без DRM и свои плейлисты по ссылке. Взять: zvuk.com → войти → F12 → Network → любой запрос → заголовок x-auth-token | Your account's x-auth-token: without it «Zvuk» is skipped, with it — download FLAC without DRM or access your playlist links. To get it: zvuk.com → sign in → F12 → Network → any request → x-auth-token header | Settings.kt:705 (подсказка диалога токена)<br>Sentence case, без ограничений<br>Инструкция, где взять токен «Звука» |
| android.settings.style.brand | По марке телефона | Match phone brand | Settings.kt:758 (вариант листа стиля)<br>Sentence case, коротко<br>Автоматический выбор стиля под марку (подпись — марка и её стиль) |
| android.settings.colors.material_note | Material You — из обоев, у марок — фирменные | Material You — colors from your wallpaper, brand styles — their own palettes | Settings.kt:767 (подпись варианта «Как в стиле»)<br>Sentence case, без ограничений<br>Как работает палитра «Как в стиле» |
| android.settings.colors.wallpaper.note | Material You для любого стиля | Material You with any style | Settings.kt:768 (подпись варианта «Из обоев»)<br>Sentence case, без ограничений<br>Пояснение к палитре из обоев |
| android.settings.vk.sheet.title | Вход в VK | Sign in to VK | Settings.kt:776 (заголовок листа)<br>Sentence case, коротко<br>Способы входа в VK |
| android.settings.vk.app | Быстрый вход через VK ID | Quick sign-in with VK ID | Settings.kt:778 (вариант листа)<br>Sentence case, коротко<br>Вход через приложение VK |
| android.settings.vk.app.note | Через приложение VK на телефоне | Uses the VK app on your phone | Settings.kt:778 (подпись варианта)<br>Sentence case, без ограничений<br>Пояснение к быстрому входу |
| android.settings.vk.web | Войти по номеру или QR | Use phone number or QR | Settings.kt:779 (вариант листа)<br>Sentence case, коротко<br>Вход через веб-страницу |
| android.settings.vk.web.note | Страница входа m.vk.com | Sign-in page at m.vk.com | Settings.kt:779 (подпись варианта)<br>Sentence case, без ограничений<br>Куда ведёт веб-вход |
| android.settings.vk.logout | Выйти из аккаунта | Sign out | Settings.kt:780 (вариант листа)<br>Sentence case, коротко<br>Выход из VK, если вход выполнен |
| android.settings.yt.google | Быстрый вход через Google | Quick sign-in with Google | Settings.kt:796 (вариант листа)<br>Sentence case, коротко<br>Вход в YouTube через Google-аккаунт |
| android.settings.yt.google.note | Введите почту и нажмите «Да» в уведомлении на телефоне | Enter your email and tap «Yes» in the prompt on your phone | Settings.kt:796 (подпись варианта)<br>Sentence case, без ограничений<br>Как проходит вход через Google |
| android.settings.yt.file | Выбрать cookies.txt | Pick cookies.txt | Settings.kt:797 (вариант листа)<br>Sentence case, коротко<br>Вход файлом cookies |
| android.settings.yt.file.note | Выгрузите на ПК расширением «Get cookies.txt» | Export on your PC with the «Get cookies.txt» extension | Settings.kt:797 (подпись варианта)<br>Sentence case, без ограничений<br>Как получить cookies.txt |
| android.settings.yt.clear | Убрать куки | Clear cookies | Settings.kt:798 (вариант листа)<br>Sentence case, коротко<br>Удалить файл cookies и выйти |
| android.settings.order.title | Свой порядок источников | Custom source order | Settings.kt:909 (строка настроек)<br>Sentence case, коротко<br>Включение ручного порядка источников |
| android.settings.order.subtitle | Удерживайте строку и перетаскивайте; выключенные источники пропускаются | Touch and hold a row to drag it; disabled sources are skipped | Settings.kt:910 (подпись строки)<br>Sentence case, без ограничений<br>Как пользоваться перетаскиванием |
| android.settings.order.state.off | Отключён | Off | Settings.kt:930 (статус источника)<br>Sentence case, коротко<br>Источник выключен переключателем |
| android.settings.order.state.no_login | Без логина пропускается | Sign-in needed | Settings.kt:931 (статус источника)<br>Sentence case, коротко<br>Soulseek без учётных данных пропускается |
| android.settings.order.state.p2p_lossless | Только «Как есть» и FLAC | «As is» and FLAC only | Settings.kt:932 (статус источника)<br>Sentence case, коротко<br>P2P поднимается лишь в lossless-режимах |
| android.settings.order.state.lossless_only | Только lossless | Lossless only | Settings.kt:933, 934 (статусы источников)<br>Sentence case, коротко<br>Источник работает только в lossless-проходах |
| android.settings.order.state.need_token | Нужен токен | Token needed | Settings.kt:935 (статус источника)<br>Sentence case, коротко<br>«Звук» без токена пропускается |
| android.settings.order.state.lossy_only | Только lossy | Lossy only | Settings.kt:937 (статус источника)<br>Sentence case, коротко<br>Hitmoz пропускается в FLAC-проходах |
| android.settings.order.state.available | Доступен | Available | Settings.kt:938 (статус источника)<br>Sentence case, коротко<br>Источник готов к работе |
| android.settings.order.state.vk_no_login | Без входа пропускается | Sign-in needed | Settings.kt:939 (статус источника)<br>Sentence case, коротко<br>VK/Яндекс без входа пропускаются |

### Настройки: диалоги аккаунтов и токенов

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.dialog.soulseek.text | Логин и пароль нужны для поиска отдельных FLAC-треков. Без них продолжают работать трекеры и magnet-ссылки. После смены учётных данных перезапустите приложение. | Username and password are needed to find individual FLAC tracks. Trackers and magnet links still work without them. Restart the app after updating your credentials. | Settings.kt:1052 (текст диалога)<br>Sentence case, без ограничений<br>Вводные к аккаунту Soulseek |
| android.settings.dialog.soulseek.login | Логин | Username | Settings.kt:1055 (плейсхолдер поля)<br>Sentence case, коротко<br>Поле логина Soulseek |
| android.settings.dialog.soulseek.password | Пароль | Password | Settings.kt:1060 (подпись поля)<br>Sentence case, коротко<br>Поле пароля Soulseek |
| android.settings.dialog.soulseek.port | Входящий порт | Incoming port | Settings.kt:1064 (плейсхолдер поля)<br>Sentence case, коротко<br>Поле порта Soulseek |
| android.settings.dialog.soulseek.port.auto | 0 — выбрать свободный порт автоматически | 0 — pick a free port automatically | Settings.kt:1066 (подсказка)<br>Sentence case, без ограничений<br>Пояснение к нулевому порту |
| android.settings.dialog.soulseek.port.invalid | Порт должен быть от 0 до 65535 | Port must be between 0 and 65535 | Settings.kt:1066 (сообщение об ошибке)<br>Sentence case, без ограничений<br>Некорректный порт |
| android.settings.btn.save | Сохранить | Save | Settings.kt:1074, 1195, 1228, 1267, 1340, 1809 (кнопки диалогов)<br>Sentence case, коротко<br>Сохранение Soulseek, ARL, токена, SOCKS, Torznab, категорий |
| android.settings.btn.cancel | Отмена | Cancel | Settings.kt:1080, 1199, 1232, 1271, 1344, 1778, 1818 (кнопки диалогов)<br>Sentence case, коротко<br>Закрытие без сохранения |
| android.settings.dialog.yandex.status.get | Получаю код… | Getting code… | Settings.kt:1090 (статус диалога)<br>Sentence case, без ограничений<br>Запрос кода устройства у Яндекса |
| android.settings.dialog.yandex.status.enter | Введите код на ya.ru/device | Enter the code at ya.ru/device | Settings.kt:1110 (статус диалога)<br>Sentence case, без ограничений<br>Код получен, ждём подтверждения |
| android.settings.dialog.yandex.status.expired | Время на вход вышло — попробуйте ещё раз | Sign-in timed out — try again | Settings.kt:1119 (статус диалога)<br>Sentence case, без ограничений<br>Код истёк |
| android.settings.dialog.yandex.status.error | Ошибка: ${e.text()} | Error: ${e.text()} | Settings.kt:1123 (статус диалога)<br>Sentence case, без ограничений<br>Сбой входа в Яндекс |
| android.settings.dialog.yandex.countdown | код действует ещё ${remainSec / 60}:${"%02d".format(remainSec % 60)} | Code expires in ${remainSec / 60}:${"%02d".format(remainSec % 60)} | Settings.kt:1145 (подпись в диалоге)<br>Sentence case, без ограничений<br>Обратный отсчёт жизни кода |
| android.settings.dialog.yandex.copy | Скопировать и открыть ya.ru/device | Copy and open ya.ru/device | Settings.kt:1154 (кнопка диалога)<br>Sentence case, коротко<br>Копирует код и открывает страницу входа |
| android.settings.clip.yandex_code | код яндекса | Yandex code | Settings.kt:1158 (метка ClipData)<br>Sentence case, коротко<br>Название скопированного кода в буфере |
| android.settings.btn.close | Закрыть | Close | Settings.kt:1166, 1401 (кнопки диалогов)<br>Sentence case, коротко<br>Закрытие диалогов Яндекса и моста |
| android.settings.dialog.arl.text | Токен своего аккаунта Deezer: с ним Deezer отдаёт FLAC. Взять: deezer.com → войти → F12 → Application → Cookies → arl | Your Deezer account token: Allows Deezer to serve FLAC. To get it: deezer.com → sign in → F12 → Application → Cookies → arl | Settings.kt:1189 (текст диалога)<br>Sentence case, без ограничений<br>Инструкция, где взять ARL |
| android.settings.btn.clear | Очистить | Clear | Settings.kt:1198, 1231, 1270, 1343 (кнопки диалогов)<br>Sentence case, коротко<br>Сброс ARL, токенов, SOCKS, Torznab |
| android.settings.dialog.token.field | токен | Token | Settings.kt:1225 (плейсхолдер поля)<br>Sentence case, коротко<br>Поле ввода общего токена (текст с маленькой буквы сохранён как в исходнике) |
| android.settings.dialog.socks.text | Прокси для P2P-трафика (Soulseek + BitTorrent): прячет peer-рукопожатия от провайдера. Укажите адрес локального прокси вашего VPN-приложения — обычно 127.0.0.1:10808 (порт смотрите в настройках Happ/v2rayNG, SOCKS, не HTTP). Пустое поле — работает напрямую. Применяется после перезапуска приложения. | Proxy for P2P traffic (Soulseek + BitTorrent): Hides peer handshakes from your ISP. Enter your VPN app's local proxy address — usually 127.0.0.1:10808 (check the port in Happ/v2rayNG settings, use SOCKS, not HTTP). Leave blank — connect directly. Takes effect after restarting the app. | Settings.kt:1256 (текст диалога)<br>Sentence case, без ограничений<br>Вводные к SOCKS-прокси P2P |
| android.settings.dialog.socks.format | Формат: host:port или socks5://логин:пароль@host:port. На ПК пустое поле ищет прокси автоматически. | Format: host:port or socks5://логин:пароль@host:port. On PC leaving this blank finds the proxy automatically. | Settings.kt:1261 (подсказка диалога)<br>Sentence case, без ограничений<br>Формат адреса прокси |
| android.settings.dialog.torznab.checked | Проверено: ${результат проверки} | Check result: ${результат проверки} | Settings.kt:1298 (результат проверки в диалоге)<br>Sentence case, без ограничений<br>Итог проверки t=caps («Проверено: » + ответ индексатора) |
| android.settings.dialog.torznab.text | Адреса API индексаторов: Prowlarr (/api/v1/search) или Jackett (/api). Несколько — через запятую или с новой строки. Ключ — общий apikey; пусто, если ключ уже внутри адреса. | Indexer API endpoints: Prowlarr (/api/v1/search) or Jackett (/api). For multiple endpoints — use commas or newlines. One apikey — for all endpoints; leave blank, if the key is already in the URL. | Settings.kt:1315 (текст диалога)<br>Sentence case, без ограничений<br>Вводные к Torznab |
| android.settings.dialog.torznab.url | Адрес Torznab | Torznab URL | Settings.kt:1318 (плейсхолдер поля)<br>Sentence case, коротко<br>Поле адресов индексаторов |
| android.settings.dialog.torznab.key | Ключ (apikey) | Key (apikey) | Settings.kt:1323 (подпись поля)<br>Sentence case, коротко<br>Поле общего apikey |
| android.settings.dialog.torznab.check | Проверить | Check | Settings.kt:1328 (кнопка диалога)<br>Sentence case, коротко<br>Проверить подключение к индексатору |

### Настройки: мост с ПК (QR), версия, журнал и Toast

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.settings.dialog.lan.title.paired | Компьютер: ${o.optString("lan_device_name").ifBlank { "пк" }} | Computer: ${o.optString("lan_device_name").ifBlank { "пк" }} | Settings.kt:1366 (заголовок диалога)<br>Sentence case, коротко<br>Диалог моста, когда пк уже спарен |
| android.settings.dialog.lan.body | Пк: ${io.github.vivegass.vgd.Lan.base(o)}\nКуки аккаунтов и секретные настройки пк можно забрать на телефон, телефон может отправлять ему ссылки из «Поделиться». | PC: ${io.github.vivegass.vgd.Lan.base(o)}\nCopy account cookies and private settings from the PC to your phone, or send links to the PC from «Share». | Settings.kt:1374 (текст диалога)<br>Sentence case, без ограничений<br>Что умеет спаренный мост |
| android.settings.dialog.lan.sync | Забрать аккаунты с пк | Import PC accounts | Settings.kt:1377 (пункт диалога)<br>Sentence case, коротко<br>Синхронизация аккаунтов и настроек с пк |
| android.settings.dialog.lan.sync.hint | YouTube, SoundCloud, Bandcamp, Яндекс, ARL, Soulseek, прокси | YouTube, SoundCloud, Bandcamp, Yandex, ARL, Soulseek, proxies | Settings.kt:1377 (подпись пункта)<br>Sentence case, без ограничений<br>Что именно синхронизируется |
| android.settings.dialog.lan.other | Подключить другой пк | Switch PC | Settings.kt:1378 (пункт диалога)<br>Sentence case, коротко<br>Перейти к спариванию нового пк |
| android.settings.dialog.lan.unpair | Отключить | Disconnect | Settings.kt:1379 (пункт диалога)<br>Sentence case, коротко<br>Разорвать пару с пк |
| android.settings.dialog.lan.howto | На пк откройте «Настройки → аккаунты и доступ → мост с телефоном», включите «приём с телефона» и покажите QR. | On your PC open «settings → accounts → phone bridge», turn on «receive from phone» and show the QR code. | Settings.kt:1382 (текст диалога)<br>Sentence case, без ограничений<br>Инструкция спаривания (тексты LAN-моста на стороне телефона) |
| android.settings.dialog.lan.scan | Сканировать QR | Scan QR | Settings.kt:1385 (пункт диалога)<br>Sentence case, коротко<br>Открыть камеру для QR с пк |
| android.settings.dialog.lan.base | Адрес пк (192.168.1.5:38517) | PC address (192.168.1.5:38517) | Settings.kt:1386 (плейсхолдер поля)<br>Sentence case, без ограничений<br>Ручной ввод адреса пк |
| android.settings.dialog.lan.code | Одноразовый код с пк | One-time PC code | Settings.kt:1387 (плейсхолдер поля)<br>Sentence case, без ограничений<br>Ручной ввод кода из QR |
| android.settings.dialog.lan.manual_note | Ручной ввод — вместо камеры: адрес и код те же, что в QR. | Manual entry — instead of the camera: Use the PC address and pairing code, as shown in the QR code. | Settings.kt:1389 (подсказка диалога)<br>Sentence case, без ограничений<br>Пояснение к ручному спариванию |
| android.settings.dialog.lan.pair | Спариться | Pair | Settings.kt:1398 (кнопка диалога)<br>Sentence case, коротко<br>Подтвердить ручное спаривание |
| android.settings.ytdlp.missing | не найден | Not found | Settings.kt:1436 (значение пункта)<br>Sentence case, коротко<br>yt-dlp не найден на устройстве |
| android.settings.version.text | Very Good Downloader для Android ${BuildConfig.VERSION_NAME} · ядро ${io.github.vivegass.vgd.core.version()}\n${ctx.packageName} | Very Good Downloader for Android ${BuildConfig.VERSION_NAME} · core ${io.github.vivegass.vgd.core.version()}\n${ctx.packageName} | Settings.kt:1443 (подпись версии)<br>Sentence case, без ограничений<br>Подпись версии приложения и ядра внизу настроек |
| android.settings.ytdlp.error | ошибка: ${e.text()} | Error: ${e.text()} | Settings.kt:1446 (значение пункта)<br>Sentence case, коротко<br>Не удалось узнать версию yt-dlp |
| android.settings.log.cookies_ok | YouTube: cookies.txt загружен — вход для музыки тоже | YouTube: cookies.txt loaded — also signed in for music | Settings.kt:1536 (запись журнала)<br>Sentence case, без ограничений<br>Куки YouTube загружены; вариант без суффикса: «YouTube: cookies.txt загружен» |
| android.settings.log.cookies_err | Ошибка: cookies.txt: ${e.text()} | Error: cookies.txt: ${e.text()} | Settings.kt:1538 (запись журнала)<br>Sentence case, без ограничений<br>Не удалось загрузить cookies.txt |
| android.settings.toast.lan_paired | Подключено к ${out.deviceName} · синхронизировано аккаунтов: ${out.accountFiles} | Connected to ${out.deviceName} · accounts synced: ${out.accountFiles} | Settings.kt:1549, 1716 (Toast и запись журнала)<br>Sentence case, без ограничений<br>Результат спаривания/синки моста (в 1716 имя по умолчанию «ПК») |
| android.settings.log.lan | Мост с пк: ${msg} | PC bridge: ${msg} | Settings.kt:1550, 1717 (запись журнала)<br>Sentence case, без ограничений<br>Итог операции моста |
| android.settings.log.lan_err | Ошибка: мост с пк: ${msg} | Error: PC bridge: ${msg} | Settings.kt:1557, 1723 (запись журнала)<br>Sentence case, без ограничений<br>Ошибка моста с пк |
| android.settings.log.ytdlp_err | Ошибка: обновление yt-dlp: ${e.text()} | Error: yt-dlp update: ${e.text()} | Settings.kt:1643 (запись журнала)<br>Sentence case, без ограничений<br>Обновление yt-dlp не удалось |
| android.settings.log.check_start | Проверка: ролик 240p (Me at the zoo) и ролик 4K (Big Buck Bunny)… | Testing: 240p video (Me at the zoo) and 4K video (Big Buck Bunny)… | Settings.kt:1653 (запись журнала)<br>Sentence case, без ограничений<br>Старт диагностики загрузки |
| android.settings.log.check_err | Ошибка: проверка: ${e.text()} | Error: Check failed: ${e.text()} | Settings.kt:1661 (запись журнала)<br>Sentence case, без ограничений<br>Диагностика не удалась |
| android.settings.log.sort_empty | Разложить: в корне папки нет неразложенных видео, скачанных программой. | Organize: In the top-level folder, there are no unsorted videos from this app. | Settings.kt:1673 (запись журнала)<br>Sentence case, без ограничений<br>«Разложить папку» не нашла кандидатов |
| android.settings.log.sort_err | Ошибка: разложить: ${e.text()} | Error: Organize: ${e.text()} | Settings.kt:1677 (запись журнала)<br>Sentence case, без ограничений<br>Раскладка папки не удалась |
| android.settings.log.lan_not_paired | Мост с пк: не настроен | PC bridge: Not set up | Settings.kt:1708 (запись журнала)<br>Sentence case, без ограничений<br>Синк без спаренного пк |
| android.settings.log.sorted | Разложено файлов: ${sortApply(p)} | Files organized: ${sortApply(p)} | Settings.kt:1775 (запись журнала)<br>Sentence case, без ограничений<br>Итог раскладки папки |
| android.settings.dialog.sort.title | Разложить ${p.size} файл(ов)? | Organize ${p.size} file(s)? | Settings.kt:1764 (заголовок диалога)<br>Sentence case, без ограничений<br>Подтверждение раскладки со списком планов |
| android.settings.dialog.topics.text | Тема видео — по ключевым словам (название ×3, плейлист ×4, теги, ник канала). Выше — важнее. | Video categories — based on keywords (title ×3, playlist ×4, tags, channel handle). Higher on the list — higher priority. | Settings.kt:1792 (текст диалога)<br>Sentence case, без ограничений<br>Вводные к редактору категорий |
| android.settings.dialog.topics.name | Название | Name | Settings.kt:1796 (плейсхолдер поля)<br>Sentence case, коротко<br>Поле названия темы |
| android.settings.dialog.topics.keywords | Ключевые слова через запятую | Comma-separated keywords | Settings.kt:1797 (плейсхолдер поля)<br>Sentence case, без ограничений<br>Поле ключевых слов темы |
| android.settings.a11y.remove | Убрать | Remove | Settings.kt:1799 (contentDescription кнопки)<br>Sentence case, коротко<br>Удалить тему в редакторе категорий |
| android.settings.dialog.topics.add | Добавить | Add | Settings.kt:1803 (кнопка диалога)<br>Sentence case, коротко<br>Добавить новую тему |
| android.settings.dialog.topics.reset | Как было | Reset | Settings.kt:1804 (кнопка диалога)<br>Sentence case, коротко<br>Вернуть темы по умолчанию |

## 5. Android notifications, sharing, sign-in and other strings

### Уведомления и каналы (Notifications.kt, DownloadService.kt, SubsWorker.kt, DownloadRecovery.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.notif.ch.progress | Загрузки | Downloads | strings.xml:17 (R.string.ch_progress)<br>Канал — Sentence case, коротко<br>Имя канала уведомлений прогресса загрузок (Notifications.kt:28) |
| android.notif.ch.done | Готово | Done | strings.xml:18 (R.string.ch_done)<br>Канал — Sentence case, коротко<br>Имя канала «скачано / не скачалось» (Notifications.kt:33); его же использует Updater для «Доступна версия» |
| android.notif.progress.queue_more | ещё $waiting в очереди | $waiting more in queue | Notifications.kt:60<br>Уведомление — Sentence case<br>Часть текста уведомления службы: сколько задач ждёт в очереди |
| android.notif.progress.queue_n | в очереди: $waiting | Queued: $waiting | Notifications.kt:66<br>Уведомление — Sentence case<br>Уведомление службы, когда ничего не качается |
| android.notif.progress.preparing | готовлюсь… | Preparing… | Notifications.kt:66<br>Уведомление — Sentence case<br>Уведомление службы при пустой очереди без ждущих |
| android.notif.progress.pause | пауза | Paused | Notifications.kt:70<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка действия «пауза» на уведомлении службы (ACTION_PAUSE_ALL) |
| android.notif.done.title_done | «Скачано: » + job.title.ifEmpty { job.url } | «Downloaded: » + job.title.ifEmpty { job.url } | Notifications.kt:92<br>Уведомление — Sentence case<br>Заголовок уведомления об успешной загрузке |
| android.notif.done.title_error | «Не скачалось: » + job.title.ifEmpty { job.url } | «Download failed: » + job.title.ifEmpty { job.url } | Notifications.kt:92<br>Уведомление — Sentence case<br>Заголовок уведомления об ошибке загрузки |
| android.notif.done.files | файлов: ${job.files.size} | Files: ${job.files.size} | Notifications.kt:86<br>Уведомление — Sentence case<br>Текст уведомления «Скачано»: сколько файлов получено |
| android.notif.done.already | уже было скачано раньше | Already downloaded | Notifications.kt:86<br>Уведомление — Sentence case<br>Текст уведомления «Скачано», когда файлов 0 (дубликат) |
| android.notif.done.error_fallback | ошибка | Error | Notifications.kt:88<br>Уведомление — Sentence case<br>Текст уведомления «Не скачалось», если ядро не вернуло описание |
| android.notif.log.fgs_limit | Android ограничил фоновую службу — восстановление загрузок поставлено в очередь WorkManager. | Android limited the background service — download recovery was queued in WorkManager. | DownloadService.kt:100<br>Журнал — Sentence case<br>onTimeout (Android 15, лимит FGS): запись во вкладку «Журнал» |
| android.notif.log.recovery_error | Ошибка: восстановление после лимита: ${e.text()} | Error: Recovery after service limit: ${e.text()} | DownloadService.kt:105<br>Журнал — Sentence case<br>Не удалось поставить recovery-запрос WorkManager |
| android.subs.log.check | Подписки по расписанию: проверяю $n | Scheduled subscriptions: Checking $n | SubsWorker.kt:36<br>Журнал — Sentence case<br>Фоновая проверка подписок раз в 6 ч (сколько проверено) |
| android.subs.log.error | Ошибка: подписки по расписанию: ${e.text()} | Error: Scheduled subscription check: ${e.text()} | SubsWorker.kt:44<br>Журнал — Sentence case<br>Сбой фоновой проверки подписок |
| android.recovery.log.continued | Восстановление загрузок: очередь продолжена. | Download recovery: Queue resumed. | DownloadRecovery.kt:49<br>Журнал — Sentence case<br>Восстановление после снятия FGS: очередь не пуста, продолжаем |
| android.recovery.log.empty | Восстановление загрузок: очередь пуста. | Download recovery: Queue is empty. | DownloadRecovery.kt:49<br>Журнал — Sentence case<br>Восстановление после снятия FGS: делать нечего |
| android.recovery.log.error | Ошибка: восстановление загрузок: ${e.text()} | Error: Download recovery: ${e.text()} | DownloadRecovery.kt:53<br>Журнал — Sentence case<br>Сбой работника восстановления |

### Share-таргет (ShareActivity.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.share.title | Скачать музыку | Download music | ShareActivity.kt:61<br>Диалог — Sentence case<br>Заголовок диалога быстрого выбора пресета для музыкальной ссылки |
| android.share.preset.high | Высокий | High | ShareActivity.kt:64<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка пресета «high» в диалоге «Скачать музыку» |
| android.share.preset.medium | Средний | Medium | ShareActivity.kt:64<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка пресета «medium» |
| android.share.preset.hi_res | Hi-Res | Hi-Res | ShareActivity.kt:64<br>Кнопка — латиница, не переводить<br>Кнопка пресета «hi_res» (уже английский термин) |
| android.share.send_pc | Отправить на ПК | To PC | ShareActivity.kt:68<br>Кнопка — Sentence case, ≤1–2 слова<br>Тональная кнопка в диалоге; видна, только если телефон спарен с ПК |
| android.share.log.sent | Мост с пк: ссылка отправлена на $base | PC bridge: Link sent to $base | ShareActivity.kt:127<br>Журнал — Sentence case<br>Ссылка успешно ушла на ПК (POST /lan/add) |
| android.share.log.fallback | Мост с пк: $err — скачаю на телефоне | PC bridge: $err — downloading on this phone | ShareActivity.kt:132<br>Журнал — Sentence case<br>ПК недоступен — загрузка ставится локально |

### Updater (Updater.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.updater.error.check | Не удалось проверить: ${e.text()} | Couldn't check for updates: ${e.text()} | Updater.kt:92<br>Ошибка/плашка — Sentence case<br>Ручная проверка обновлений не удалась |
| android.updater.log.found | Доступна версия ${found.version} (сейчас ${current()}) | Version ${found.version} available (current version ${current()}) | Updater.kt:90<br>Журнал — Sentence case<br>Найдена новая версия (запись в журнал) |
| android.updater.log.check_error | Внимание: проверка обновлений: ${e.text()} | Caution: Update check: ${e.text()} | Updater.kt:93<br>Журнал — Sentence case<br>Сбой проверки обновлений |
| android.updater.log.downloaded | Обновление ${info.version} скачано, контрольная сумма совпала | Update ${info.version} downloaded, checksum verified | Updater.kt:177<br>Журнал — Sentence case<br>APK скачан, SHA-256 сошёлся |
| android.updater.error.download | Не скачалось: ${e.text()} | Download failed: ${e.text()} | Updater.kt:181<br>Ошибка/плашка — Sentence case<br>Ошибка скачивания APK |
| android.updater.log.download_error | Ошибка: обновление ${info.version}: ${e.text()} | Error: Update ${info.version}: ${e.text()} | Updater.kt:182<br>Журнал — Sentence case<br>То же событие, запись в журнал |
| android.updater.notif.title | Обновление ${info.version} | Update ${info.version} | Updater.kt:190<br>Уведомление — Sentence case<br>Заголовок уведомления прогресса скачивания |
| android.updater.notif.progress | ${done * 100 / total}% · ${done / 1_048_576} из ${total / 1_048_576} МБ | ${done * 100 / total}% · ${done / 1_048_576} of ${total / 1_048_576} MB | Updater.kt:191<br>Уведомление — Sentence case<br>Текст прогресса: проценты и мегабайты |
| android.updater.notif.downloading | скачиваю… | Downloading… | Updater.kt:191<br>Уведомление — Sentence case<br>Текст уведомления, пока размер неизвестен |
| android.updater.log.installing | Ставлю обновление ${info.version}… | Installing update ${info.version}… | Updater.kt:228<br>Журнал — Sentence case<br>PackageInstaller начал установку |
| android.updater.error.install | Не установилось: ${e.text()} | Installation failed: ${e.text()} | Updater.kt:230<br>Ошибка/плашка — Sentence case<br>Исключение при установке APK |
| android.updater.log.install_error | Ошибка: установка обновления: ${e.text()} | Error: Update installation: ${e.text()} | Updater.kt:231<br>Журнал — Sentence case<br>Запись о той же ошибке |
| android.updater.log.installed | Обновление установлено | Update installed | Updater.kt:249<br>Журнал — Sentence case<br>STATUS_SUCCESS от PackageInstaller |
| android.updater.error.status_code | код $status | Code $status | Updater.kt:251<br>Ошибка — Sentence case<br>Фолбэк, когда система не дала текста ошибки установки |
| android.updater.error.key_mismatch | Не установилось: APK подписан другим ключом — удалите старую версию и поставьте новую вручную | Installation failed: APK signed with a different key — uninstall the old version and install the new one manually | Updater.kt:255<br>Ошибка — Sentence case<br>FAILURE_CONFLICT / FAILURE_INCOMPATIBLE |
| android.updater.error.install_msg | Не установилось: $msg | Installation failed: $msg | Updater.kt:256<br>Ошибка — Sentence case<br>Прочие ошибки установки с текстом системы |
| android.updater.log.install_error_msg | Ошибка: установка обновления: $msg | Error: Update installation: $msg | Updater.kt:259<br>Журнал — Sentence case<br>Запись об ошибке установки с текстом системы |
| android.updater.notif.found_title | Доступна версия ${info.version} | Version ${info.version} available | Updater.kt:286<br>Уведомление — Sentence case<br>Уведомление из фоновой проверки раз в 6 ч |
| android.updater.notif.found_text | Very Good Downloader — нажмите, чтобы обновить | Very Good Downloader — Update ready, tap to install | Updater.kt:287<br>Уведомление — Sentence case<br>Текст того же уведомления |

### Вход в аккаунты (LoginActivity.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.login.title.vk | Вход в VK | Sign in to VK | LoginActivity.kt:74<br>Заголовок — Sentence case<br>Заголовок верхней панели окна входа VK |
| android.login.title.soundcloud | Вход в SoundCloud | Sign in to SoundCloud | LoginActivity.kt:75<br>Заголовок — Sentence case<br>Заголовок окна входа SoundCloud |
| android.login.title.bandcamp | Вход в Bandcamp | Sign in to Bandcamp | LoginActivity.kt:76<br>Заголовок — Sentence case<br>Заголовок окна входа Bandcamp |
| android.login.title.khinsider | Проверка KHInsider | Verify KHInsider | LoginActivity.kt:77<br>Заголовок — Sentence case<br>Заголовок окна прохождения проверки Cloudflare KHInsider |
| android.login.title.youtube | Вход в YouTube | Sign in to YouTube | LoginActivity.kt:78<br>Заголовок — Sentence case<br>Заголовок окна входа YouTube |
| android.login.cd.close | Закрыть | Close | LoginActivity.kt:116<br>Скринридер — Sentence case, ≤1–2 слова<br>contentDescription кнопки «назад» в окне входа |
| android.login.done | готово | Done | LoginActivity.kt:119<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка «готово» в правой части верхней панели окна входа |
| android.login.log.soundcloud_ok | SoundCloud: вход выполнен | SoundCloud: Signed in | LoginActivity.kt:396<br>Журнал — Sentence case<br>Куки SoundCloud сохранены в аккаунт ядра |
| android.login.log.soundcloud_fail | SoundCloud: вход не найден — куки не сохранены | SoundCloud: Not signed in — cookies weren't saved | LoginActivity.kt:396<br>Журнал — Sentence case<br>Вход не обнаружен при закрытии окна |
| android.login.log.bandcamp_ok | Bandcamp: вход выполнен | Bandcamp: Signed in | LoginActivity.kt:403<br>Журнал — Sentence case<br>Куки Bandcamp сохранены |
| android.login.log.bandcamp_fail | Bandcamp: вход не найден — куки не сохранены | Bandcamp: Not signed in — cookies weren't saved | LoginActivity.kt:403<br>Журнал — Sentence case<br>Вход не обнаружен |
| android.login.log.khinsider_ok | KHInsider: проверка cloudflare пройдена | KHInsider: Cloudflare check passed | LoginActivity.kt:409<br>Журнал — Sentence case<br>Чистый DOM, состояние «ready» записано в ядро |
| android.login.log.youtube_ok | YouTube: сохранено кук — $n (cookies.txt) | YouTube: Cookies saved — $n (cookies.txt) | LoginActivity.kt:413<br>Журнал — Sentence case<br>Куки YouTube сохранены в cookies.txt и аккаунт ядра |
| android.login.log.youtube_fail | YouTube: вход не найден — куки не сохранены | YouTube: Not signed in — cookies weren't saved | LoginActivity.kt:413<br>Журнал — Sentence case<br>Вход не обнаружен |
| android.login.log.error | Ошибка: вход: ${e.text()} | Error: Sign-in: ${e.text()} | LoginActivity.kt:518<br>Журнал — Sentence case<br>Сбой сохранения аккаунта (saveAccount) |
| android.login.cookies.header | # Very Good Downloader: вход в $name на телефоне | # Very Good Downloader: $name sign-in on phone | LoginActivity.kt:499<br>Файл-заголовок — Sentence case<br>Шапка cookies.txt / accounts/*.txt (формат Netscape); $name — YouTube/SoundCloud/Bandcamp |

### QR-скан (ScanActivity.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.scan.toast.no_camera | Без камеры — введите адрес и код вручную | No camera — enter the address and code manually | ScanActivity.kt:46<br>Тост — Sentence case<br>Отказ в доступе к камере — открывается ручной ввод |
| android.scan.hint.camera | Наведите камеру на QR-код на пк\n(настройки пк → «мост с телефоном») | Point your camera at the QR code on your PC\n(PC settings → «phone bridge») | ScanActivity.kt:61<br>Подсказка — Sentence case<br>Подпись над камерой (\n — перенос строки внутри текста) |
| android.scan.btn.manual | Ввести вручную | Enter manually | ScanActivity.kt:66<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка ручного ввода адреса и кода |
| android.scan.log.camera | Ошибка: камера: ${e.message ?: e} | Error: Camera: ${e.message ?: e} | ScanActivity.kt:90<br>Журнал — Sentence case<br>Камера не открылась — сразу показывается ручной диалог |
| android.scan.hint.address | адрес пк: 192.168.1.5:38517 | PC address: 192.168.1.5:38517 | ScanActivity.kt:125<br>Поле-hint — Sentence case<br>Подсказка поля адреса в ручном диалоге |
| android.scan.hint.code | одноразовый код с пк | One-time PC code | ScanActivity.kt:126<br>Поле-hint — Sentence case<br>Подсказка поля одноразового кода |
| android.scan.dialog.title | Мост с пк | PC bridge | ScanActivity.kt:130<br>Диалог — Sentence case<br>Заголовок диалога ручного ввода пары |
| android.scan.dialog.ok | Готово | Done | ScanActivity.kt:132<br>Кнопка — Sentence case, ≤1–2 слова<br>Положительная кнопка ручного диалога |
| android.scan.dialog.cancel | Отмена | Cancel | ScanActivity.kt:141 (также ShareActivity.kt:76)<br>Кнопка — Sentence case, ≤1–2 слова<br>Отрицательная кнопка ручного диалога; то же слово — кнопка отмены в ShareActivity |
| android.scan.toast.need_both | Нужны и адрес, и код | Enter the address, then the code | ScanActivity.kt:138<br>Тост — Sentence case<br>Заполнены не оба поля ручного ввода |

### LAN-мост телефона (Lan.kt, MainActivity.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.lan.error.no_answer | пк не отвечает: ${e.message ?: e.toString()} | PC isn't responding: ${e.message ?: e.toString()} | Lan.kt:145<br>Ошибка — Sentence case<br>Короткая причина сетевых сбоев (clean()); вариант той же строки — Lan.kt:238 (${it.message ?: it}) |
| android.lan.hint.unreachable | нет связи с $base: проверьте, что ПК включён и телефон в той же сети, и разрешите порт 38517 для vgd-gui.exe в брандмауэре Windows | Can't reach $base: Check that the PC is on, connect your phone to the same network, and allow port 38517 for vgd-gui.exe in Windows Firewall | Lan.kt:149–151<br>Ошибка-подсказка — Sentence case<br>Честная подсказка, когда телефон не достучался до ПК (фаервол/сеть/VPN) |
| android.lan.default_device | телефон | Phone | Lan.kt:167 (также Lan.kt:189)<br>Имя устройства — Sentence case<br>Имя телефона по умолчанию при спаривании, если модель пуста |
| android.lan.error.no_address | нет адреса пк | Missing PC address | Lan.kt:170<br>Ошибка — Sentence case<br>pairFull: пустой адрес |
| android.lan.error.no_address_or_code | нет адреса пк или кода пары | Missing PC address or pairing code | Lan.kt:204<br>Ошибка — Sentence case<br>pairAndSync: пустой адрес или код |
| android.lan.error.code_bad | Код не подошёл: просрочен или уже использован | Invalid code: Expired or already used | Lan.kt:180<br>Ошибка — Sentence case<br>HTTP 403 при POST /pair |
| android.lan.error.pc_http | пк ответил ошибкой $code | PC returned error $code | Lan.kt:180 (также Lan.kt:236, Lan.kt:251)<br>Ошибка — Sentence case<br>ПК вернул не-2xx; три места с одной фразой |
| android.lan.error.no_token | пк не выдал токен | PC didn't issue a token | Lan.kt:183<br>Ошибка — Sentence case<br>В ответе /pair нет paired_token |
| android.lan.error.not_configured | мост не настроен | PC bridge not set up | Lan.kt:232 (также Lan.kt:247)<br>Ошибка — Sentence case<br>addToPc / syncBundle без адреса или токена |
| android.lan.error.token_rejected | пк не признал токен — заново отсканируйте QR | PC rejected the token — scan the QR code again | Lan.kt:235 (также Lan.kt:250)<br>Ошибка — Sentence case<br>HTTP 403: токен пары недействителен |
| android.lan.error.envelope_version | неизвестная версия конверта | Unknown envelope version | Lan.kt:259<br>Ошибка — Sentence case<br>Расшифровка sync-bundle: v != 1 |
| android.lan.error.nonce | повреждённый nonce | Invalid nonce | Lan.kt:263<br>Ошибка — Sentence case<br>Расшифровка: nonce не 12 байт |
| android.lan.error.envelope_broken | конверт повреждён или токен чужой: ${e.message ?: e.javaClass.simpleName} | Envelope is corrupted or the token doesn't match: ${e.message ?: e.javaClass.simpleName} | Lan.kt:271<br>Ошибка — Sentence case<br>GCM-таг не сошёлся при расшифровке bundle |
| android.lan.fallback_name | ПК | PC | Lan.kt:219<br>Имя — Sentence case<br>Имя ПК по умолчанию в SyncOutcome, если не пришло |
| android.lan.toast.paired | Подключено к ${out.deviceName} · синхронизировано аккаунтов: ${out.accountFiles} | Connected to ${out.deviceName} · accounts synced: ${out.accountFiles} | MainActivity.kt:70<br>Тост — Sentence case<br>Успешный pair+sync по deep link vgd://pair (тост и запись в журнал) |
| android.lan.log.paired | Мост с пк: $msg | PC bridge: $msg | MainActivity.kt:71<br>Журнал — Sentence case<br>Запись об успехе спаривания |
| android.lan.log.paired_error | Ошибка: мост с пк: $msg | Error: PC bridge: $msg | MainActivity.kt:77<br>Журнал — Sentence case<br>Ошибка спаривания/синка из deep link |

### Шпаргалка (MusicGuideSheet.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.guide.banner | Источники: готовы $readyCount из $totalCount · Как выжать максимум? | Sources: $readyCount of $totalCount ready · How do I get the best quality? | MusicGuideSheet.kt:50<br>Плашка — Sentence case<br>Плашка готовности на Главной; нажатие открывает шпаргалку |
| android.guide.chip | ? Гид | ? Guide | MusicGuideSheet.kt:80<br>Чип — Sentence case, ≤1–2 слова<br>Чип рядом с полосой пресетов, когда плашка скрыта |
| android.guide.title | Шпаргалка по источникам и качеству | Guide to sources and quality | MusicGuideSheet.kt:153<br>Заголовок — Sentence case<br>Заголовок нижнего листа шпаргалки |
| android.guide.card.qr.title | Перенос с компьютера | Import from PC | MusicGuideSheet.kt:162<br>Строка — Sentence case<br>Название строки QR-переноса входов с ПК |
| android.guide.card.qr.sub | Уже настроил аккаунты на компьютере? Перенеси все входы в 1 тап по QR-коду! | Already set up your accounts on PC? Copy all your sign-ins in 1 tap with a QR code! | MusicGuideSheet.kt:163<br>Подпись — Sentence case<br>Подпись строки QR-переноса |
| android.guide.badge.synced | ✓ Синхронизировано с ПК | ✓ Synced | MusicGuideSheet.kt:168<br>Бейдж — Sentence case, ≤1–2 слова<br>Бейдж, если lanPaired = true |
| android.guide.action.scan | Сканировать QR с ПК | Scan QR | MusicGuideSheet.kt:170<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка запуска ScanActivity |
| android.guide.card.daily | База на каждый день — Средний / Высокий | Everyday picks — Medium / High | MusicGuideSheet.kt:177<br>Заголовок раздела — Sentence case<br>Раздел «база» шпаргалки |
| android.guide.vk.title | ВК | VK | MusicGuideSheet.kt:179<br>Строка — Sentence case, ≤1–2 слова<br>Название источника VK в шпаргалке |
| android.guide.vk.sub | ~70% любых треков и русской сцены за 8 сек | ~70% of tracks including Russian releases in 8 sec | MusicGuideSheet.kt:179<br>Подпись — Sentence case<br>Описание источника VK |
| android.guide.badge.active | ✓ Активен | ✓ Active | MusicGuideSheet.kt:181 (также MusicGuideSheet.kt:188, MusicGuideSheet.kt:210)<br>Бейдж — Sentence case, ≤1–2 слова<br>Источник включён и готов; VK / Яндекс Музыка / KHInsider |
| android.guide.badge.off | Выключено | Off | MusicGuideSheet.kt:182 (также MusicGuideSheet.kt:189)<br>Бейдж — Sentence case, ≤1–2 слова<br>Вход есть, но источник выключен галочкой |
| android.guide.action.login | Войти | Sign in | MusicGuideSheet.kt:183 (также MusicGuideSheet.kt:190)<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка входа VK / Яндекс Музыка |
| android.guide.yandex.sub | официальный CD-FLAC с Плюсом за 5–8 сек | Official CD-quality FLAC with Plus in 5–8 sec | MusicGuideSheet.kt:186<br>Подпись — Sentence case<br>Описание источника Яндекс Музыка |
| android.guide.badge.out_of_box | ✓ Из коробки | ✓ Ready | MusicGuideSheet.kt:194 (также MusicGuideSheet.kt:196)<br>Бейдж — Sentence case, ≤1–2 слова<br>NetEase и Hitmoz работают без настройки |
| android.guide.netease.sub | бесплатный мировой и азиатский FLAC | Free FLAC from global and Asian catalogs | MusicGuideSheet.kt:194<br>Подпись — Sentence case<br>Описание источника NetEase |
| android.guide.hitmoz.sub | в «среднем» качает русские и поп-треки за секунды из коробки, даже без аккаунтов — только lossy | On «Medium» it grabs Russian and pop tracks in seconds out of the box, no account needed — lossy only | MusicGuideSheet.kt:196<br>Подпись — Sentence case<br>Описание источника Hitmoz (MP3) |
| android.guide.card.flac | Охота за FLAC, Hi-Res 24-bit и редкостями | Find FLAC, 24-bit Hi-Res and rarities | MusicGuideSheet.kt:200<br>Заголовок раздела — Sentence case<br>Раздел lossless-источников шпаргалки |
| android.guide.soulseek.sub | главная P2P-сеть аудиофилов 24/192; впиши любой придуманный логин/пароль | The go-to P2P network for 24/192 audio; pick any username/password | MusicGuideSheet.kt:201<br>Подпись — Sentence case<br>Описание источника Soulseek |
| android.guide.badge.configured | ✓ Настроен | ✓ Set up | MusicGuideSheet.kt:203 (также MusicGuideSheet.kt:229)<br>Бейдж — Sentence case, ≤1–2 слова<br>Soulseek / Torznab настроены |
| android.guide.action.soulseek_login | Ввести логин | Enter login | MusicGuideSheet.kt:205<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка настройки Soulseek |
| android.guide.khinsider.sub | крупнейший архив игровых OST во FLAC; один клик по галочке Cloudflare | The largest archive of game OSTs in FLAC; complete the Cloudflare check once | MusicGuideSheet.kt:208<br>Подпись — Sentence case<br>Описание источника KHInsider |
| android.guide.action.khi_refresh | Нужно обновить | Update needed | MusicGuideSheet.kt:211<br>Кнопка — Sentence case, ≤1–2 слова<br>Состояние «expired»: проверка Cloudflare устарела |
| android.guide.action.khi_check | Пройти проверку | Verify | MusicGuideSheet.kt:212<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка прохождения Cloudflare-проверки |
| android.guide.bc_zvuk.title | Bandcamp и Звук | Bandcamp and Zvuk | MusicGuideSheet.kt:215<br>Строка — Sentence case, ≤1–2 слова<br>Название строки (Звук — сервис ЗВУК) |
| android.guide.bc_zvuk.sub | $0 релизы Bandcamp и Internet Archive работают сами; вход для покупок Bandcamp или токена СберПрайма | $0 releases on Bandcamp and Internet Archive work out of the box; sign in for Bandcamp purchases or a SberPrime token | MusicGuideSheet.kt:215<br>Подпись — Sentence case<br>Описание источников Bandcamp/Звук |
| android.guide.badge.ready | ✓ Готово | ✓ Ready | MusicGuideSheet.kt:217<br>Бейдж — Sentence case, ≤1–2 слова<br>Bandcamp + Звук настроены |
| android.guide.action.setup | Настроить | Set up | MusicGuideSheet.kt:219 (также MusicGuideSheet.kt:231)<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка настройки Bandcamp/Звук и Torznab |
| android.guide.card.torznab | Торрент-индексаторы — необязательно | Torrent indexers — optional | MusicGuideSheet.kt:225<br>Заголовок раздела — Sentence case<br>Раздел торрент-индексаторов |
| android.guide.trackers.title | Трекеры | Trackers | MusicGuideSheet.kt:226<br>Строка — Sentence case, ≤1–2 слова<br>Название строки открытых трекеров |
| android.guide.trackers.sub | открытые трекеры уже встроены | Public trackers are built in | MusicGuideSheet.kt:226<br>Подпись — Sentence case<br>Описание строки трекеров |
| android.guide.badge.active_pl | ✓ Активны | ✓ Active | MusicGuideSheet.kt:226<br>Бейдж — Sentence case, ≤1–2 слова<br>Бейдж строки «Трекеры» |
| android.guide.torznab.sub | Prowlarr/Jackett на своём сервере — только если уже есть; обычному пользователю не нужно | Self-hosted Prowlarr/Jackett — only if you already use it; most people don't need it | MusicGuideSheet.kt:227<br>Подпись — Sentence case<br>Описание Torznab |

### Каталог (Catalog.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.catalog.searching | Ищу в каталоге… | Searching catalog… | Catalog.kt:138<br>Строка статуса — Sentence case<br>Пока поиск по каталогу выполняется |
| android.catalog.what | Что скачать? | What do you want to download? | Catalog.kt:138<br>Строка статуса — Sentence case<br>Подсказка над результатами поиска по названию |
| android.catalog.cd.hide | Скрыть | Hide | Catalog.kt:139 (также MusicGuideSheet.kt:62)<br>Скринридер — Sentence case, ≤1–2 слова<br>contentDescription крестика: скрыть результаты каталога; там же — скрытие плашки шпаргалки |
| android.catalog.error.no_answer | Каталог не ответил${err?.let { ": $it" } ?: ""}. «Скачать» всё равно найдёт трек. | Catalog didn't respond${err?.let { ": $it" } ?: ""}. «Download» can still find the track. | Catalog.kt:145<br>Ошибка — Sentence case<br>Каталог не ответил; поиск обычным «Скачать» доступен |
| android.catalog.error.empty | В каталоге ничего не нашлось — «Скачать» поищет трек по названию. | No catalog matches — «Download» will search by track name. | Catalog.kt:149<br>Подсказка — Sentence case<br>Ноль результатов в каталоге |
| android.catalog.section.artists | Исполнители | Artists | Catalog.kt:154<br>Раздел — Sentence case, ≤1–2 слова<br>Заголовок секции результатов |
| android.catalog.section.albums | Альбомы | Albums | Catalog.kt:155 (также Catalog.kt:189 — чип KINDS)<br>Раздел/чип — Sentence case, ≤1–2 слова<br>Заголовок секции и чип фильтра релизов |
| android.catalog.section.tracks | Треки | Tracks | Catalog.kt:156<br>Раздел — Sentence case, ≤1–2 слова<br>Заголовок секции результатов |
| android.catalog.more | Ещё $hidden | $hidden more | Catalog.kt:164<br>Кнопка — Sentence case, ≤1–2 слова<br>Развернуть скрытые результаты (за пределами 1/3/4) |
| android.catalog.cd.disco | Дискография | Discography | Catalog.kt:183<br>Скринридер — Sentence case, ≤1–2 слова<br>contentDescription значка «›» у исполнителя |
| android.catalog.cd.download | Скачать | Download | Catalog.kt:183 (также Catalog.kt:287 — кнопка)<br>Кнопка/скринридер — Sentence case, ≤1–2 слова<br>contentDescription значка скачивания у трека/альбома; то же слово — кнопка в листе дискографии и вкладка app.tab_download |
| android.catalog.kind.single_pl | Синглы | Singles | Catalog.kt:189<br>Чип — Sentence case, ≤1–2 слова<br>Чип фильтра релизов (KINDS) |
| android.catalog.kind.compiles_pl | Сборники | Compilations | Catalog.kt:189<br>Чип — Sentence case, ≤1–2 слова<br>Чип фильтра релизов (KINDS) |
| android.catalog.kind.single | Сингл | Single | Catalog.kt:192<br>Метка — Sentence case, ≤1–2 слова<br>kindName() — подпись типа релиза в списке |
| android.catalog.kind.compile | Сборник | Compilation | Catalog.kt:193<br>Метка — Sentence case, ≤1–2 слова<br>kindName() — подпись типа релиза |
| android.catalog.kind.album | Альбом | Album | Catalog.kt:194<br>Метка — Sentence case, ≤1–2 слова<br>kindName() — подпись типа релиза |
| android.disco.error.link | не понял ссылку на исполнителя | Couldn't read the artist link | Catalog.kt:219<br>Ошибка — Sentence case<br>error() при разборе ссылки на исполнителя |
| android.disco.subtitle | Дискография · папки «год - альбом» | Discography · «Year - album» folders | Catalog.kt:235<br>Подпись — Sentence case<br>Подпись под именем исполнителя в листе дискографии |
| android.disco.error | Не вышло: $err | Couldn't load releases: $err | Catalog.kt:239<br>Ошибка — Sentence case<br>Не удалось загрузить дискографию |
| android.disco.loading | Загружаю релизы… | Loading releases… | Catalog.kt:243<br>Строка статуса — Sentence case<br>Пока список релизов грузится |
| android.disco.chip.live | Концертные $nl | Live $nl | Catalog.kt:257<br>Чип — Sentence case, ≤1–2 слова<br>Чип «концертные релизы» с количеством |
| android.disco.chip.nodup | Без повторов | Dedupe | Catalog.kt:258<br>Чип — Sentence case, ≤1–2 слова<br>Чип исключения дубликатов |
| android.disco.mark.live | концертный | Live | Catalog.kt:274<br>Метка — Sentence case, ≤1–2 слова<br>Пометка релиза в списке (joinToString « · ») |
| android.disco.mark.dup | другая версия | Alt version | Catalog.kt:274<br>Метка — Sentence case, ≤1–2 слова<br>Пометка релиза-дубликата |
| android.disco.selected | Выбрано: $n из ${a.releases.size} | Selected: $n of ${a.releases.size} | Catalog.kt:282<br>Строка статуса — Sentence case<br>Счётчик выбранных релизов |
| android.disco.subscribe | Подписаться | Subscribe | Catalog.kt:284<br>Кнопка — Sentence case, ≤1–2 слова<br>Подписка на дискографию Deezer |
| android.disco.popular | Популярное | Top tracks | Catalog.kt:285<br>Кнопка — Sentence case, ≤1–2 слова<br>Скачать топ-треки исполнителя |

### Подписки (Subs.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.subs.title | Подписки | Subscriptions | Subs.kt:112 (также Subs.kt:142 — заголовок группы)<br>Заголовок — Sentence case<br>Заголовок экрана и заголовок группы списка; то же слово — вкладка app.tab_subs |
| android.subs.count | Каналов и плейлистов: ${it.size} | Channels and playlists: ${it.size} | Subs.kt:112<br>Подзаголовок — Sentence case<br>Подзаголовок экрана подписок |
| android.subs.placeholder | Ссылка на канал или плейлист | Channel or playlist link | Subs.kt:121<br>Поле-hint — Sentence case<br>Placeholder поля добавления подписки |
| android.subs.type.video | Видео | Video | Subs.kt:122<br>Сегмент — Sentence case, ≤1–2 слова<br>Переключатель типа подписки (сегмент 1) |
| android.subs.type.audio | Только звук | Audio only | Subs.kt:122<br>Сегмент — Sentence case, ≤1–2 слова<br>Переключатель типа подписки (сегмент 2) |
| android.subs.add | Подписаться | Subscribe | Subs.kt:125<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка добавления подписки (то же слово — Catalog.kt:284) |
| android.subs.footer.first_check | Первая проверка только запоминает, что уже есть на канале; дальше качаются новые видео. | On the first check, the app records what's already on the channel; after that only new videos are downloaded. | Subs.kt:135<br>Футер группы — Sentence case<br>Пояснение к автопроверке подписок |
| android.subs.toggle.auto | Проверять раз в 6 часов | Check every 6 hours | Subs.kt:136<br>Переключатель — Sentence case<br>Тумблер автопроверки подписок |
| android.subs.toggle.auto_hint | Только по Wi-Fi и при заряженной батарее | Only on Wi-Fi with enough battery | Subs.kt:136<br>Подпись — Sentence case<br>Подпись тумблера автопроверки |
| android.subs.checked_at | «Проверена » + дата (формат d MMM, HH:mm) | «Checked » + date (format d MMM, HH:mm) | Subs.kt:145<br>Строка — Sentence case<br>Статус подписки: время последней проверки |
| android.subs.never_checked | Ещё не проверялась | Never checked | Subs.kt:145<br>Строка — Sentence case<br>Подписка ни разу не проверялась |
| android.subs.audio_only_mark | только звук | Audio only | Subs.kt:148<br>Метка — Sentence case, ≤1–2 слова<br>Метка подписки «только звук» (joinToString « · ») |
| android.subs.cd.check | Проверить | Check | Subs.kt:154<br>Скринридер — Sentence case, ≤1–2 слова<br>contentDescription кнопки ручной проверки подписки |
| android.subs.cd.remove | Отписаться | Unsubscribe | Subs.kt:155<br>Скринридер — Sentence case, ≤1–2 слова<br>contentDescription кнопки удаления подписки |
| android.subs.check_all | Проверить все | Check all | Subs.kt:164<br>Кнопка — Sentence case, ≤1–2 слова<br>Кнопка ручной проверки всех подписок |
| android.subs.empty.title | Подписок пока нет | No subscriptions yet | Subs.kt:169<br>Заголовок пустого состояния — Sentence case<br>EmptyState на пустом экране подписок |
| android.subs.empty.body | Вставьте ссылку на канал или плейлист — новые видео будут скачиваться сами. | Paste a channel or playlist link — new videos will download automatically. | Subs.kt:169<br>Подсказка — Sentence case<br>Текст пустого состояния подписок |

### Прочее: Vgd.kt (журнал ядра) и скрытые агенты (VkAgent, KhinsiderAgent, SpotifyAgent)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.vgd.log.start | Very Good Downloader для Android ${BuildConfig.VERSION_NAME} (ядро ${io.github.vivegass.vgd.core.version()}) | Very Good Downloader for Android ${BuildConfig.VERSION_NAME} (core ${io.github.vivegass.vgd.core.version()}) | Vgd.kt:87<br>Журнал — Sentence case<br>Первая строка журнала после поднятия ядра |
| android.vgd.log.ytdlp_old | yt-dlp $v старше 45 дней — обновляю… | yt-dlp $v is over 45 days old — updating… | Vgd.kt:112<br>Журнал — Sentence case<br>Автообновление вшитого yt-dlp перед первой загрузкой |
| android.vgd.log.ytdlp_done | yt-dlp обновлён: $nv | yt-dlp updated: $nv | Vgd.kt:114<br>Журнал — Sentence case<br>yt-dlp обновлён до версии $nv |
| android.vgd.log.ytdlp_error | Внимание: не удалось обновить yt-dlp: ${e.text()} | Caution: Couldn't update yt-dlp: ${e.text()} | Vgd.kt:116<br>Журнал — Sentence case<br>Сбой автообновления yt-dlp |
| android.vgd.log.error | Ошибка: $e | Error: $e | Vgd.kt:157 (также Vgd.kt:169, Vgd.kt:181)<br>Журнал — Sentence case<br>Сбой постановки ссылки в очередь (add / addWith / addWithOpts) |
| android.agent.vk.error.not_logged | нет входа в VK — «Настройки → Аккаунты → войти в VK» | Not signed in to VK — «Settings → Accounts → Sign in to VK» | VkAgent.kt:117 (также VkAgent.kt:126)<br>Ошибка — Sentence case<br>Поиск VK без входа; подсказка пути к входу |
| android.agent.vk.error.page | страница VK не загрузилась (нет связи) | VK page didn't load (offline) | VkAgent.kt:121<br>Ошибка — Sentence case<br>Скрытый WebView VK не поднялся за 40 с |
| android.agent.vk.error.timeout | VK не ответил за 30 с | VK didn't respond within 30 s | VkAgent.kt:135<br>Ошибка — Sentence case<br>Нет ответа от vk_agent.js за 30 с |
| android.agent.khinsider.error.page | страница khinsider не загрузилась (нет связи) | KHInsider page didn't load (offline) | KhinsiderAgent.kt:133<br>Ошибка — Sentence case<br>Скрытый WebView KHInsider не поднялся за 40 с |
| android.agent.khinsider.error.expired | cloudflare_expired: проверка cloudflare устарела — пройдите её заново в настройках | cloudflare_expired: Cloudflare check expired — verify again in settings | KhinsiderAgent.kt:138<br>Ошибка — Sentence case<br>Проверка Cloudflare истекла (префикс cloudflare_expired — машинный код в тексте) |
| android.agent.khinsider.error.timeout | khinsider не ответил за 45 с | KHInsider didn't respond within 45 s | KhinsiderAgent.kt:147<br>Ошибка — Sentence case<br>Нет ответа от khinsider_agent.js за 45 с |
| android.agent.spotify.error.timeout | страница Spotify не ответила за 6 минут | Spotify page didn't respond within 6 minutes | SpotifyAgent.kt:71<br>Ошибка — Sentence case<br>Скрытый WebView Spotify не собрал плейлист за 6 минут |

### Kit, тема, обложки (Kit.kt, Theme.kt, Images.kt)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| android.kit.cd.selected | выбрано | Selected | Kit.kt:826<br>Скринридер — Sentence case, ≤1–2 слова<br>contentDescription галочки выбранного пункта в ChoiceSheet (кроме стиля Material You) |
| android.theme.style.auto | По марке телефона | Match phone brand | Theme.kt:55<br>Пункт выбора — Sentence case<br>Подпись стиля «auto» в списке стилей оформления |
| android.images.platform.yandex | Яндекс Музыка | Yandex Music | Images.kt:50<br>Название платформы — Sentence case<br>Название платформы для строки статуса и contentDescription значка-заглушки |
| android.images.platform.list | Список | List | Images.kt:59<br>Название платформы — Sentence case, ≤1–2 слова<br>Платформа vgdlist: (список ссылок) |
| android.images.platform.link | Ссылка | Link | Images.kt:60<br>Название платформы — Sentence case, ≤1–2 слова<br>Платформа по умолчанию для нераспознанной ссылки |

### Манифест и ресурсы (strings.xml, AndroidManifest.xml, res/xml, themes.xml, drawables)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| app.app_name | Very Good Downloader | Very Good Downloader | strings.xml:3<br>Имя приложения — латиница, не переводить<br>android:label приложения (AndroidManifest.xml:54); заголовок уведомления-заглушки Notifications.kt:65 |
| app.share_label | VGD: скачать | VGD: Download | strings.xml:4<br>Share-метка — Sentence case, ≤1–2 слова<br>android:label ShareActivity (AndroidManifest.xml:90); цель «Поделиться» |
| app.share_audio_label | VGD: звук | VGD: Audio | strings.xml:5<br>Share-метка — Sentence case, ≤1–2 слова<br>android:label activity-alias ShareAudio (AndroidManifest.xml:132); вторая цель «Поделиться» |
| app.sc_video_short | Видео | Video | strings.xml:6<br>Ярлык — Sentence case, ≤1–2 слова<br>Короткий ярлык Direct Share «Видео» (Shortcuts.kt:21) |
| app.sc_video_long | Скачать видео | Download video | strings.xml:7<br>Ярлык — Sentence case, ≤1–2 слова<br>Длинный ярлык Direct Share «Видео» (Shortcuts.kt:21) |
| app.sc_audio_short | Звук | Audio | strings.xml:8<br>Ярлык — Sentence case, ≤1–2 слова<br>Короткий ярлык Direct Share «Звук» (Shortcuts.kt:22) |
| app.sc_audio_long | Скачать только звук | Audio only | strings.xml:9<br>Ярлык — Sentence case, ≤1–2 слова<br>Длинный ярлык Direct Share «Звук» (Shortcuts.kt:22) |
| app.share_added | Добавлено в очередь Very Good Downloader | Added to the Very Good Downloader queue | strings.xml:10<br>Тост — Sentence case<br>Тост после добавления видео-ссылки: ShareActivity.kt:84, ClipActivity.kt:29 |
| app.share_added_audio | Добавлено в очередь: только звук | Added to queue: Audio only | strings.xml:11<br>Тост — Sentence case<br>Тост после добавления аудио-ссылки: ShareActivity.kt:51, ShareActivity.kt:103, ShareActivity.kt:112, ClipActivity.kt:29 |
| app.share_no_link | Нет ссылки для скачивания | No download link | strings.xml:12<br>Тост — Sentence case<br>В поделённом тексте не нашлось ссылки (ShareActivity.kt:45) |
| app.clip_no_link | В буфере обмена нет ссылки | No link on the clipboard | strings.xml:13<br>Тост — Sentence case<br>Плитка/ярлык при пустом буфере без ссылки (ClipActivity.kt:24) |
| app.tile_label | Скачать из буфера | Clipboard download | strings.xml:14<br>Плитка — Sentence case, ≤1–2 слова<br>android:label плитки Quick Settings ClipTileService (AndroidManifest.xml:183) |
| app.lan_sent_to_pc | Отправлено на пк | Sent to PC | strings.xml:15<br>Тост — Sentence case, ≤1–2 слова<br>Ссылка ушла на ПК (ShareActivity.kt:126) |
| app.lan_pc_unreachable | Пк не отвечает — качаю на телефоне | PC isn't responding — downloading on your phone | strings.xml:16<br>Тост — Sentence case<br>ПК недоступен, загрузка локально (ShareActivity.kt:131) |
| app.tab_download | Скачать | Download | strings.xml:19<br>Вкладка — Sentence case, ≤1–2 слова<br>Подпись нижней навигации (используется в ui/App.kt — вне этого блока); дублирует слово android.catalog.cd.download |
| app.tab_subs | Подписки | Subscriptions | strings.xml:20<br>Вкладка — Sentence case, ≤1–2 слова<br>Подпись вкладки (ui/App.kt); дублирует слово android.subs.title |
| app.tab_log | Журнал | Log | strings.xml:21<br>Вкладка — Sentence case, ≤1–2 слова<br>Подпись вкладки журнала (ui/App.kt) |
| app.tab_settings | Настройки | Settings | strings.xml:22<br>Вкладка — Sentence case, ≤1–2 слова<br>Подпись вкладки настроек (ui/App.kt) |

## 6.1. Core music source cascade

### Поиск и попытки каскада

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.dl.progress.list_tracks | Получаю список треков… | loading tracklist… | music_dl.rs:600 — статус (p.message)<br>короткая строка статуса карточки<br>Начало задачи на музыку: загрузчик разбирает ссылку (плейлист/альбом/трек) перед каскадом. |
| casc.dl.search.no_tracks | В ссылке нет треков (плейлист пустой или закрыт). | no tracks in this link (playlist is empty or private). | music_dl.rs:620 — ошибка (fail)<br>lowercase, без ограничений<br>Список треков из сервиса оказался пустым (закрытый/пустой плейлист) — задача завершается ошибкой. |
| casc.dl.list.count | {} «{}»: {total} трек(ов){} | {} «{}»: {total} track(s){} | music_dl.rs:654 — лог<br>lowercase, без ограничений<br>Подтверждение разбора списка: имя сервиса, название плейлиста, сколько всего треков; {1} — имя плейлиста, {total} — число треков. |
| casc.dl.list.count_limit | , качаю первые {} | , downloading the first {} | music_dl.rs:658 — лог (хвост строки 654)<br>lowercase, без ограничений<br>Хвост предыдущей строки при ограничении количества: докладывает, сколько треков будет качаться из списка. |
| casc.dl.list.notice | Внимание: {n} | caution: {n} | music_dl.rs:627 — лог<br>lowercase, без ограничений<br>Список вернул служебную заметку (n — текст заметки из music.rs, блок списка); выводится в журнал и на карточку. |
| casc.dl.progress.searching | Ищу: {} | searching: {} | music_dl.rs:837 — статус (p.message)<br>короткая строка статуса карточки<br>Очередной трек плейлиста отдан рабочему потоку; {0} — «исполнитель — название». |
| casc.dl.progress.search_on | Ищу на {label}: {} | searching {label}: {} | music_dl.rs:1623, 1666, 1699, 1730, 1752, 1774, 1805, 1837, 1862, 1908 (каскад), 4569 (бенчмарк) — статус (p.message)<br>короткая строка статуса карточки<br>Начат перебор источника: {label} — подпись источника («Яндекс Музыке», «трекерах», «Звук», «YouTube»…), {0} — трек. |
| casc.dl.progress.specify_track | Уточняю трек: {} | identifying track: {} | music_dl.rs:1347 — статус (p.message)<br>короткая строка статуса карточки<br>У трека нет ISRC — загрузчик спрашивает его у каталога Deezer перед каскадом. |
| casc.dl.progress.ia_check | Internet Archive: «{}» — проверяю раздачу… | Internet Archive: «{}» — checking item… | music_dl.rs:3017 — статус (p.message)<br>короткая строка статуса карточки<br>Перебор раздач выдачи archive.org: {0} — название раздачи (или её id, если названия нет). |
| casc.dl.progress.bandcamp_check | Bandcamp: проверяю «{}»… | Bandcamp: checking «{}»… | music_dl.rs:3305 — статус (p.message)<br>короткая строка статуса карточки<br>Проверка кандидата-релиза Bandcamp (доступность $0/куплен, совпадение трека) до скачивания. |
| casc.dl.progress.taking_yandex | Беру с Яндекса: {} | downloading from Yandex: {} | music_dl.rs:3760 — статус (p.message)<br>короткая строка статуса карточки<br>Прямая загрузка потока по аккаунту Яндекс Музыки (id трека известен). |
| casc.dl.progress.taking_own_bandcamp | Пробую сам Bandcamp: {} | trying Bandcamp directly: {} | music_dl.rs:2181 — статус (p.message)<br>короткая строка статуса карточки<br>Последний эшелон каскада: yt-dlp качает оригинальный mp3-128 со страницы трека Bandcamp. |
| casc.dl.search.failed | поиск не удался | search failed | music_dl.rs:4121 — ошибка (fail)<br>lowercase, без ограничений<br>yt-dlp-поиск по источнику вернулся без ошибки — дефолтный текст причины, если ошибок в выводе нет. |
| casc.dl.search.no_match | ничего похожего не нашлось | no match found | music_dl.rs:1574, 2170 (каскад), 4567 (бенчмарк) — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>Ни один кандидат источника не совпал по названию/длительности; дефолтная причина отказа источника и итоговая ошибка трека. |
| casc.dl.attempt.ok.from | взял с {label} | downloaded from {label} | music_dl.rs:1127 («взял с {from}»), 1676, 1709, 1735, 1757, 1784, 1815, 1842, 1872, 2147 — причина успеха каскада<br>короткая причина (одна строка, карточка каскада)<br>Источник дал файл, все проверки пройдены; {label} — подпись источника («Deezer», «Hi-Res (Tidal/Qobuz)»…). |
| casc.dl.attempt.ok.on | взял на {label} | downloaded from {label} | music_dl.rs:1635 — причина успеха каскада<br>короткая причина (одна строка, карточка каскада)<br>P2P-источник (Soulseek/трекеры) отдал трек; вариант с «на» — по падежу подписи. |
| casc.dl.attempt.ok.bandcamp | взял с Bandcamp | downloaded from Bandcamp | music_dl.rs:2190 — причина успеха каскада<br>короткая причина (одна строка, карточка каскада)<br>Финальный эшелон Bandcamp (yt-dlp по странице трека) успешно скачал файл. |
| casc.dl.attempt.ok.yandex | взял с Яндекс Музыки | downloaded from Yandex Music | music_dl.rs:1241 — причина успеха каскада<br>короткая причина (одна строка, карточка каскада)<br>Прямая загрузка по аккаунту Яндекса прошла все проверки. |
| casc.dl.log.took_vk | «{}» — взял из VK. | «{}» — downloaded from VK. | music_dl.rs:1120 — лог<br>lowercase, без ограничений<br>Трек с ключом vk: скачан напрямую с VK (ранний путь каскада). |
| casc.dl.log.took_with_label | «{}» — взял с {label}{note}. | «{}» — downloaded from {label}{note}. | music_dl.rs:2140 — лог<br>lowercase, без ограничений<br>Кандидат yt-dlp-поиска принят; note — приписка о сверке по звуку («, звук совпал с оригиналом на 95% (эталон Deezer)»). |
| casc.dl.log.took_deezer | «{}» — взял с Deezer ({}). | «{}» — downloaded from Deezer ({}). | music_dl.rs:2447 — лог<br>lowercase, без ограничений<br>Пул ARL Deezer скачал трек; {1} — фактический формат (flac/mp3 320). |
| casc.dl.log.took_hires | «{}» — взял с Hi-Res шлюза (Tidal/Qobuz). | «{}» — downloaded from a Hi-Res gateway (Tidal/Qobuz). | music_dl.rs:2482 — лог<br>lowercase, без ограничений<br>Публичный Hi-Res шлюз отдал настоящий FLAC. |
| casc.dl.log.took_khinsider | «{}» — взял с KHInsider ({}). | «{}» — downloaded from KHInsider ({}). | music_dl.rs:2828 — лог<br>lowercase, без ограничений<br>Трек игровых саундтреков скачан с KHInsider; {1} — расширение (FLAC/MP3). |
| casc.dl.log.took_hitmoz | «{}» — взял с Hitmoz (MP3). | «{}» — downloaded from Hitmoz (MP3). | music_dl.rs:2869 — лог<br>lowercase, без ограничений<br>Зеркало Hitmoz отдало MP3 (lossy-источник). |
| casc.dl.log.took_ia | «{}» — взял с Internet Archive («{}»). | «{}» — downloaded from Internet Archive («{}»). | music_dl.rs:3092 — лог<br>lowercase, без ограничений<br>Раздача archive.org скачана; {1} — название раздачи. |
| casc.dl.log.took_ia_key | «{}» — взял с Internet Archive. | «{}» — downloaded from Internet Archive. | music_dl.rs:3131 — лог<br>lowercase, без ограничений<br>FLAC-файл из списка (ключ ia:identifier:путь) скачан напрямую. |
| casc.dl.log.took_ia_file | Internet Archive: «{}» — файл «{}»{} | Internet Archive: «{}» — file «{}»{} | music_dl.rs:3041 — лог<br>lowercase, без ограничений<br>Выбран файл внутри раздачи archive.org; {1} — имя файла, {2} — приписка про WAV (следующая строка). |
| casc.dl.log.ia_wav |  (WAV — перекодирую в FLAC) |  (WAV — converting to FLAC) | music_dl.rs:3045 — лог (хвост строки 3041)<br>lowercase, без ограничений<br>Хвост предыдущей строки: в раздаче нет FLAC, берётся резервный WAV с последующим перекодированием. |
| casc.dl.log.took_bandcamp | «{}» — взял с Bandcamp ({}). | «{}» — downloaded from Bandcamp ({}). | music_dl.rs:3225 — лог<br>lowercase, без ограничений<br>FLAC со страницы релиза Bandcamp ($0 или куплен); {1} — расширение. |
| casc.dl.log.took_netease | «{}» — взял с NetEase ({}). | «{}» — downloaded from NetEase ({}). | music_dl.rs:3379 — лог<br>lowercase, без ограничений<br>Пул шлюзов NetEase отдал FLAC; {1} — путь получения (значения в двух следующих строках). |
| casc.dl.log.netease_gateway | шлюз | gateway | music_dl.rs:3384 — лог (значение {1} строки 3379)<br>lowercase, без ограничений<br>FLAC получен публичным шлюзом Meting/NCMA. |
| casc.dl.log.netease_reserve | резерв MUSIC_U | MUSIC_U fallback | music_dl.rs:3382 — лог (значение {1} строки 3379)<br>lowercase, без ограничений<br>FLAC получен резервным способом — через пользовательскую cookie MUSIC_U. |
| casc.dl.log.took_zvuk | «{}» — взял со Звука (flac). | «{}» — downloaded from Zvuk (FLAC). | music_dl.rs:3421 — лог<br>lowercase, без ограничений<br>Прямой FLAC по токену «Звука». |
| casc.dl.log.took_yandex | «{}» — взял с Яндекс Музыки ({codec}). | «{}» — downloaded from Yandex Music ({codec}). | music_dl.rs:3780 — лог<br>lowercase, без ограничений<br>Прямая загрузка по аккаунту Яндекса; {codec} — кодек потока (flac/flac-mp4/mp3/aac). |
| casc.dl.log.took_p2p | «{}» — взял на {label} ({source_description}). | «{}» — downloaded from {label} ({source_description}). | music_dl.rs:3740 — лог<br>lowercase, без ограничений<br>P2P-источник отдал FLAC (Soulseek/трекеры); {source_description} — описание конкретного пира/раздачи от движка. |
| casc.dl.log.took_quality | «{}»: {q} | «{}»: {q} | music_dl.rs:4227 — лог<br>lowercase, без ограничений<br>Скачивание шло от аккаунта пользователя; q — что дал аккаунт (значения в account_quality, кириллический вариант — следующая строка). |
| casc.dl.log.soundcloud_original | SoundCloud — оригинальный файл автора | SoundCloud — original file from the creator | music_dl.rs:4987 — лог (значение {q} строки 4227)<br>lowercase, без ограничений<br>Аккаунт SoundCloud дал оригинальный формат загрузки автора (format_id=download). |
| casc.dl.log.khinsider_album | KHInsider: альбом «{}», трек «{}» | KHInsider: album «{}», track «{}» | music_dl.rs:2746 — лог<br>lowercase, без ограничений<br>Поиск по KHInsider выбрал альбом и трек; {0} — название альбома, {1} — название трека. |

### Причины отказов источников

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.dl.fail.flac_oversampled | flac пережат из lossy (спектр) | fake lossless upscaled from lossy (spectrum check) | music_dl.rs:1116, 1200, 1248, 1279, 1305, 1628, 1671, 1704, 1738, 1760, 1779, 1810, 1867, 2201 — причина отказа каскада<br>короткая причина (одна строка, карточка каскада)<br>Анти-фейк по спектру выдал фейковый «FLAC» (апскейл из mp3) — файл удалён, источник помечен проваленным. |
| casc.dl.fail.flac_oversampled_plain | flac пережат из lossy | fake lossless upscaled from lossy | music_dl.rs:2089 — причина отказа каскада<br>короткая причина (одна строка, карточка каскада)<br>То же для кандидата yt-dlp-цикла (причина без уточнения «спектр»). |
| casc.dl.fail.flac_oversampled_found | нашёлся flac, но пережат из lossy | found FLAC, but it was upscaled from lossy | music_dl.rs:1629, 1672, 1705, 1739, 1761, 1780, 1811, 1868, 2197 (last_err каскада), 4872, 4884, 4893, 4902, 4911, 4920, 4929, 4938 (ошибка турнира Hi-Res) — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>Итоговая причина трека/попытки: найденный «lossless» на деле сжатый — ищется дальше или турнир его отбраковывает. |
| casc.dl.fail.sound_mismatch | звук не совпал с оригиналом | audio didn't match the original | music_dl.rs:2124, 2823, 3085 — причина отказа каскада<br>короткая причина (одна строка, карточка каскада)<br>Сверка по отпечатку: кандидат — кавер/ремикс/не та запись; файл удалён. |
| casc.dl.fail.sound_mismatch_found | нашлись похожие, но звук не совпал с оригиналом | found similar tracks, but the audio didn't match the original | music_dl.rs:2127, 3499 — причина отказа каскада<br>короткая причина (одна строка, карточка каскада)<br>Итоговая причина источника после нескольких кандидатов с несовпавшим звуком. |
| casc.dl.skip.p2p_absent | P2P нет в этой сборке | P2P unavailable in this build | music_dl.rs:1457 (каскад), 4482 (бенчмарк), 4879 (турнир) — причина пропуска<br>короткая причина (одна строка, карточка каскада)<br>Сборка без feature «p2p»: Soulseek и трекеры пропускаются. |
| casc.dl.skip.slsk_login | нужен вход Soulseek | Soulseek sign-in needed | music_dl.rs:1478 — причина пропуска<br>короткая причина (одна строка, карточка каскада)<br>Soulseek указан в каскаде, но логин/пароль не заданы в настройках. |
| casc.dl.skip.lossless_only | участвует только в flac/«как есть» | only used for FLAC/«as is» | music_dl.rs:1480, 1487, 1499, 1503, 1516, 1532 — причина пропуска<br>короткая причина (одна строка, карточка каскада)<br>Источник отдаёт только lossless (hi-res, Internet Archive, NetEase, Звук, Bandcamp), а целевой формат — mp3/opus. |
| casc.dl.skip.zvuk_token | нужен токен Звука | Zvuk token needed | music_dl.rs:1514 — причина пропуска<br>короткая причина (одна строка, карточка каскада)<br>«Звук» без токена в настройках не участвует. |
| casc.dl.skip.hitmoz_lossy | hitmoz — только lossy (MP3) | Hitmoz — lossy only (MP3) | music_dl.rs:1538 — причина пропуска<br>короткая причина (одна строка, карточка каскада)<br>Hitmoz пропущен в строгом lossless-проходе «высокого» (уместен только в lossy-фоллбэке). |
| casc.dl.skip.yt_frozen | YouTube временно заморожен на 15 мин (анти-бот / таймаут) | YouTube on cooldown for 15 min (bot protection / timeout) | music_dl.rs:20 (константа), 1613 — причина пропуска<br>короткая причина (одна строка, карточка каскада)<br>Breaker заморозил YouTube/YouTube Music после анти-бота/таймаутов; все их запросы пропускаются до разморозки. |
| casc.dl.fail.uncensored_gate | релиз после 2026-05-01 без пометки uncensored — при «оригинал без цензуры» пропуск | release after 2026-05-01 not marked uncensored — skipped with «uncensored original» on | music_dl.rs:2049 — причина отказа кандидата<br>короткая причина (одна строка, карточка каскада)<br>Настройка «оригинал без цензуры»: свежий релиз YouTube/SoundCloud отдаёт очищенную версию по умолчанию — кандидат отброшен. |
| casc.dl.fail.yandex_duration_file | длительность файла не та | file duration mismatch | music_dl.rs:2069 — причина отказа кандидата<br>короткая причина (одна строка, карточка каскада)<br>Длительность CDN-файла Яндекса расходится с искомой больше чем на 4 с — не тот трек. |
| casc.dl.fail.yandex_duration_mismatch | на Яндексе длительность файла не совпала | Yandex file duration mismatch | music_dl.rs:2071 (каскад), 4634 (бенчмарк) — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>Итоговая причина попытки Яндекса после несовпавшей длительности. |
| casc.dl.fail.yandex_codec_format | Яндекс отдал {codec}, а нужен формат «{yformat}» | Yandex returned {codec}, need «{yformat}» | music_dl.rs:1984 — причина отказа кандидата<br>короткая причина (одна строка, карточка каскада)<br>Строгий lossless-проход: кодек потока Яндекса не соответствует целевому формату. |
| casc.dl.fail.yandex_codec_lossless | Яндекс отдал {codec}, а нужен lossless — ищу настоящий FLAC дальше. | Yandex returned {codec}, need lossless — still looking for genuine FLAC. | music_dl.rs:3772 — ошибка (fail)<br>lowercase, без ограничений<br>yandex_download в строгом режиме получил сжатый поток — трек пропускается, каскад ищет FLAC. |
| casc.dl.fail.yandex_no_flac | на Яндексе FLAC не нашёлся | FLAC not found on Yandex | music_dl.rs:4852 — ошибка (fail, турнир)<br>lowercase, без ограничений<br>Ни один кандидат Яндекса в турнире не отдал FLAC-поток. |
| casc.dl.fail.no_title | нет названия для поиска | no title to search for | music_dl.rs:1334 — ошибка (fail)<br>lowercase, без ограничений<br>У трека после метаданных осталось пустое название — искать по списку нечем. |
| casc.dl.fail.link_unclear | не понял ссылку | couldn't read link | music_dl.rs:1039 — ошибка (fail)<br>lowercase, без ограничений<br>yt-dlp не разобрал ссылку как плейлист или трек (SoundCloud/YouTube Music). |
| casc.dl.fail.no_replace | недоступен на сервисе, замену не ищу (выключено в настройках музыки) | unavailable at source, not looking for a replacement (disabled in music settings) | music_dl.rs:1229 — ошибка (fail)<br>lowercase, без ограничений<br>Строгий режим без «замены»: трек недоступен на своём сервисе и перебор замен запрещён настройкой music_no_replace. |
| casc.dl.fail.no_flac_found | честный FLAC не найден | no genuine FLAC found | music_dl.rs:1393, 4788 — ошибка (fail)<br>lowercase, без ограничений<br>Пресет «высокий»/турнир: настоящего FLAC нет, а политика no_flac_action = Skip — трек не скачан. |
| casc.dl.fail.bandcamp_not_free | нет прямого скачивания (не $0 и не куплен) | no direct download (neither $0 nor purchased) | music_dl.rs:3198 — причина отказа (совпадение-условие на 1212)<br>короткая причина (одна строка, карточка каскада)<br>Релиз Bandcamp платный и не куплен — штатный пропуск; строка 1212 ищет этот текст в ошибке, чтобы пометить пропуск. |
| casc.dl.fail.bandcamp_no_match | на Bandcamp похожего не нашлось | no match on Bandcamp | music_dl.rs:3252, 3296, 3298 — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>Поиск /search Bandcamp не дал подходящих кандидатов. |
| casc.dl.fail.bandcamp_timeout | сеть: Bandcamp не ответил вовремя | network: Bandcamp timed out | music_dl.rs:3260 — ошибка (fail)<br>lowercase, без ограничений<br>Бюджет поиска Bandcamp (~8 с) исчерпан до запроса — источник пропущен по таймауту. |
| casc.dl.fail.bandcamp_no_track | на Bandcamp нет трека «{}» | Bandcamp doesn't have the track «{}» | music_dl.rs:3322 — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>В релизе-кандидате Bandcamp несколько треков и нужного названия среди них нет; {0} — название трека. |
| casc.dl.fail.bandcamp_duration | на Bandcamp длительность не совпала | duration mismatch on Bandcamp | music_dl.rs:3327 — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>Длительность найденного трека Bandcamp не в допуске относительно искомой. |
| casc.dl.fail.hires_nothing | на Hi-Res шлюзах lossless не нашлось | lossless not found on Hi-Res gateways | music_dl.rs:2493 — ошибка (fail)<br>lowercase, без ограничений<br>Штатный итог «не нашлось» шлюзов Tidal/Qobuz (breaker не двигается). |
| casc.dl.fail.netease_nothing | на шлюзах NetEase lossless не нашёлся | lossless not found on NetEase gateways | music_dl.rs:3393 — ошибка (fail)<br>lowercase, без ограничений<br>Пул шлюзов NetEase и резерв MUSIC_U не дали FLAC. |
| casc.dl.fail.zvuk_token_missing | нужен токен «Звука» (Настройки → Аккаунты → Звук) | «Zvuk» token needed (settings → accounts → zvuk) | music_dl.rs:3404 — ошибка (fail)<br>lowercase, без ограничений<br>Прямой FLAC «Звука» запрошен без токена — подсказка, где его ввести. |
| casc.dl.fail.zvuk_no_flac | на «Звуке» FLAC недоступен (нет подписки или прав) | on «Zvuk» FLAC unavailable (no subscription or permissions) | music_dl.rs:3431 — ошибка (fail)<br>lowercase, без ограничений<br>Токен есть, но сервис не отдал lossless для этого трека. |
| casc.dl.fail.khinsider_no_match | на KHInsider похожего трека нет | no match on KHInsider | music_dl.rs:2714 — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>Дефолтный итог поиска по альбомам KHInsider. |
| casc.dl.fail.khinsider_album_no_flac | в альбоме «{album}» нет FLAC | album «{album}» has no FLAC | music_dl.rs:2734 — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>В lossless-формате альбом KHInsider только с MP3 не подходит. |
| casc.dl.fail.khinsider_bad_key | не понял ключ трека KHInsider | couldn't read the KHInsider track key | music_dl.rs:2773 — ошибка (fail)<br>lowercase, без ограничений<br>Ключ списка khinsider:альбом:слаг не распарсился. |
| casc.dl.fail.khinsider_no_flac | на KHInsider нет FLAC (только MP3) — в lossless не годится | no FLAC on KHInsider (MP3 only) — skipped for lossless | music_dl.rs:2802 — ошибка (fail)<br>lowercase, без ограничений<br>На странице трека нет FLAC, а формат строгий lossless. |
| casc.dl.fail.khinsider_no_mp3 | на KHInsider нет MP3 | no MP3 on KHInsider | music_dl.rs:2804 — ошибка (fail)<br>lowercase, без ограничений<br>На странице трека нет MP3 (lossy-формат). |
| casc.dl.fail.hitmoz_no_match | на Hitmoz похожего не нашлось | no match on Hitmoz | music_dl.rs:2861 — ошибка (fail)<br>lowercase, без ограничений<br>Поиск по зеркалам Hitmoz не дал кандидатов. |
| casc.dl.fail.ia_no_match | в Internet Archive похожего FLAC нет | no matching FLAC on Internet Archive | music_dl.rs:2902 — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>Дефолтный итог перебора раздач archive.org (все запросы). |
| casc.dl.fail.ia_bad_key | не понял ключ трека Internet Archive | couldn't read the Internet Archive track key | music_dl.rs:3119 — ошибка (fail)<br>lowercase, без ограничений<br>Ключ списка ia:identifier:путь не распарсился. |
| casc.dl.fail.ia_not_flac | в ключе Internet Archive не FLAC-файл | Internet Archive key doesn't point to a FLAC file | music_dl.rs:3123 — ошибка (fail)<br>lowercase, без ограничений<br>Прямая загрузка по ключу разрешена только для .flac. |
| casc.dl.fail.ia_duration | длительность не совпала ({real:.0} с вместо {wd:.0} с) | duration mismatch ({real:.0} s instead of {wd:.0} s) | music_dl.rs:3067 — причина отказа<br>короткая причина (одна строка, карточка каскада)<br>Реальная (ffmpeg) длительность файла раздачи расходится с искомой больше чем на 7 с; подставляются секунды. |
| casc.dl.fail.drm_only | нашлась только защищённая версия (DRM, обычно SoundCloud Go+) — её скачать нельзя, на других сайтах трека нет | only a protected version found (DRM, usually SoundCloud Go+) — it can't be downloaded, and no other site has the track | music_dl.rs:2239 — итоговая причина отказа<br>lowercase, без ограничений<br>Все источники дали только DRM-поток; каскад завершается этой формулировкой. |
| casc.dl.fail.sources_no_answer | источники не отвечают (сеть в порядке) | sources aren't responding (network is fine) | music_dl.rs:2249 — итоговая причина отказа<br>lowercase, без ограничений<br>Последняя ошибка была сетевой при живом интернете — мёртвые шлюзы, а не оффлайн. |
| casc.dl.fail.torrent_no_flac | в раздаче нет FLAC-файлов | torrent has no FLAC files | music_dl.rs:2300 — ошибка (fail, magnet)<br>lowercase, без ограничений<br>Метаданные BitTorrent-раздачи не содержат ни одного FLAC. |
| casc.dl.fail.dir_create | Не удалось создать папку: {e} | couldn't create folder: {e} | music_dl.rs:648, 2280 — ошибка (fail)<br>lowercase, без ограничений<br>Не создаётся папка задачи/раздачи; {e} — системная ошибка ОС. |
| casc.dl.fail.transfer | не перенести файл: {e} | couldn't move file: {e} | music_dl.rs:3222 — ошибка (fail)<br>lowercase, без ограничений<br>Скачанный FLAC Bandcamp не удалось скопировать в папку трека. |
| casc.dl.fail.tmp_file | временный файл: {e} | temporary file: {e} | music_dl.rs:4287 — ошибка (fail)<br>lowercase, без ограничений<br>Не записан временный info-json для yt-dlp. |
| casc.dl.fail.ytdlp_error | yt-dlp завершился с ошибкой | yt-dlp exited with an error | music_dl.rs:4186, 4353 — ошибка (fail)<br>lowercase, без ограничений<br>yt-dlp упал без конкретной строки ошибки — дефолтный текст. |
| casc.dl.fail.no_file | файл не появился | output file missing | music_dl.rs:4370 — ошибка (fail)<br>lowercase, без ограничений<br>yt-dlp отчитался об успехе, но итогового аудиофайла на диске нет. |
| casc.dl.fail.ffmpeg_code | FFmpeg завершился с кодом {code:?} | FFmpeg exited with code {code:?} | music_dl.rs:3717 — ошибка (fail)<br>lowercase, без ограничений<br>P2P→FFmpeg: процесс выдал ошибку без текста в stderr; подставляется код выхода. |
| casc.dl.fail.ffmpeg_bad_flac | FFmpeg не создал корректный FLAC-файл | FFmpeg didn't produce a valid FLAC file | music_dl.rs:3731 — ошибка (fail)<br>lowercase, без ограничений<br>У файла после FFmpeg нет заголовка fLaC — результат выброшен. |
| casc.dl.fail.remux_ffmpeg | ffmpeg не собрал FLAC | ffmpeg couldn't remux FLAC | music_dl.rs:327 — ошибка (Err из flac_mp4_remux_file)<br>lowercase, без ограничений<br>Ремукс flac-in-mp4 не удался и ffmpeg не оставил текста ошибки. |
| casc.dl.fail.ffmpeg_start | ffmpeg не запустился: {e} | couldn't start ffmpeg: {e} | music_dl.rs:3888 — ошибка (fail)<br>lowercase, без ограничений<br>WAV→FLAC: процесс ffmpeg не стартовал; {e} — системная ошибка. |
| casc.dl.fail.wav_transcode | WAV → FLAC: ffmpeg не перекодировал{} | WAV → FLAC: ffmpeg couldn't convert{} | music_dl.rs:3900 — ошибка (fail)<br>lowercase, без ограничений<br>Перекодирование WAV из раздачи не удалось; хвост {} — последняя строка stderr ffmpeg. |
| casc.dl.fail.tournament_unknown | неизвестный источник турнира «{other}» | unknown shootout source «{other}» | music_dl.rs:4944 — ошибка (fail)<br>lowercase, без ограничений<br>В турнир попал идентификатор без обработчика (не должен происходить). |
| casc.dl.bench.unknown_source | неизвестный источник «{other}» | unknown source «{other}» | music_dl.rs:4483 — ошибка бенчмарка<br>lowercase, без ограничений<br>`vgd bench`: передано имя источника без ветки обработки. |
| casc.dl.bench.yandex_codec | Яндекс отдал {codec}, а нужен lossless | Yandex returned {codec}, need lossless | music_dl.rs:4600 — ошибка бенчмарка<br>lowercase, без ограничений<br>Ветвь бенчмарка: кодек Яндекса не lossless для замера. |
| casc.dl.log.failed_service | «{}» не скачался с сервиса ({}) — ищу замену. | «{}» couldn't download from the source ({}) — looking for a replacement. | music_dl.rs:1140 — лог<br>lowercase, без ограничений<br>Ранний путь «свой сервис» упал; {1} — первая строка ошибки, каскад идёт дальше. |
| casc.dl.log.unavailable_service | «{}» недоступен на сервисе ({}) — ищу замену. | «{}» unavailable at source ({}) — looking for a replacement. | music_dl.rs:1178 — лог<br>lowercase, без ограничений<br>Трек недоступен на своём сервисе (DRM/удалён); {1} — первая строка ошибки. |
| casc.dl.log.not_fit_service | «{}» не подошёл с сервиса — ищу замену. | «{}» didn't match on the source service — looking for a replacement. | music_dl.rs:1110 — лог<br>lowercase, без ограничений<br>Файл со своего сервиса отброшен анти-фейком. |
| casc.dl.log.not_fit_bandcamp | «{}» не подошёл с Bandcamp — ищу замену. | «{}» didn't match on Bandcamp — looking for a replacement. | music_dl.rs:1197 — лог<br>lowercase, без ограничений<br>Прямой FLAC Bandcamp отброшен анти-фейком. |
| casc.dl.log.fail_bandcamp | «{}» не скачался с Bandcamp ({}) — ищу замену. | «{}» couldn't download from Bandcamp ({}) — looking for a replacement. | music_dl.rs:1221 — лог<br>lowercase, без ограничений<br>Прямая загрузка Bandcamp упала; {1} — первая строка ошибки. |
| casc.dl.log.bandcamp_nodownload | «{}»: нет прямого скачивания с Bandcamp (не $0 и не куплен) — ищу замену. | «{}»: no direct download from Bandcamp (neither $0 nor purchased) — looking for a replacement. | music_dl.rs:1216 — лог<br>lowercase, без ограничений<br>Релиз платный и не куплен — штатный пропуск и поиск замены. |
| casc.dl.log.bandcamp_paid | «{}»: Bandcamp — {} — ищу дальше. | «{}»: Bandcamp — {} — trying other sources. | music_dl.rs:1887 — лог<br>lowercase, без ограничений<br>Каскадный поиск Bandcamp: {1} — причина пропуска (PAID_SKIP_REASON из bandcamp_dl.rs, «нет прямого скачивания…»). |
| casc.dl.log.bandcamp_ytdlp | Bandcamp (yt-dlp): {line} | Bandcamp (yt-dlp): {line} | music_dl.rs:2215, 2230 — лог<br>lowercase, без ограничений<br>Финальный эшелон Bandcamp упал; {line} — первая строка ошибки. |
| casc.dl.log.not_fit_yandex | «{}» не подошёл с Яндекса — ищу замену. | «{}» didn't match on Yandex — looking for a replacement. | music_dl.rs:1245 — лог<br>lowercase, без ограничений<br>FLAC Яндекса отброшен анти-фейком. |
| casc.dl.log.fail_yandex | «{}» не скачался с Яндекса ({}) — ищу замену. | «{}» couldn't download from Yandex ({}) — looking for a replacement. | music_dl.rs:1260 — лог<br>lowercase, без ограничений<br>Прямая загрузка Яндекса упала; {1} — первая строка ошибки. |
| casc.dl.log.not_fit_khinsider | «{}» не подошёл с KHInsider — ищу замену. | «{}» didn't match on KHInsider — looking for a replacement. | music_dl.rs:1276 — лог<br>lowercase, без ограничений<br>Трек KHInsider отброшен анти-фейком. |
| casc.dl.log.fail_khinsider | «{}» не скачался с KHInsider ({}) — ищу замену. | «{}» couldn't download from KHInsider ({}) — looking for a replacement. | music_dl.rs:1288 — лог<br>lowercase, без ограничений<br>Загрузка с KHInsider упала; {1} — первая строка ошибки. |
| casc.dl.log.not_fit_ia | «{}» не подошёл с Internet Archive — ищу замену. | «{}» didn't match on Internet Archive — looking for a replacement. | music_dl.rs:1302 — лог<br>lowercase, без ограничений<br>Трек archive.org отброшен анти-фейком. |
| casc.dl.log.fail_ia | «{}» не скачался с Internet Archive ({}) — ищу замену. | «{}» couldn't download from Internet Archive ({}) — looking for a replacement. | music_dl.rs:1314 — лог<br>lowercase, без ограничений<br>Прямая загрузка archive.org упала; {1} — первая строка ошибки. |
| casc.dl.log.skip_p2p_lossy | soulseek, трекеры, hi-res и Internet Archive участвуют только в формате flac/«как есть» — «{}» ищу в lossy. | Soulseek, trackers, Hi-Res and Internet Archive are only used for FLAC/«as is» — looking for a lossy copy of «{}». | music_dl.rs:1467, 1494 — лог<br>lowercase, без ограничений<br>Одноразовое пояснение на трек, почему P2P/архивы не участвуют в lossy-формате. |
| casc.dl.log.ia_duration_mismatch | Internet Archive: «{}» — длительность файла {:.0} с не совпала с искомой ({:.0} с) — мимо. | Internet Archive: «{}» — file duration {:.0} s doesn't match the target ({:.0} s) — skipping. | music_dl.rs:3061 — лог<br>lowercase, без ограничений<br>Файл раздачи удалён из-за несовпавшей длительности; подставляются реальные и искомые секунды. |

### Пул аккаунтов и сеть

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.dl.net.source_down | Связи с {label} нет ({line}) — интернет в целом жив, идём дальше по каскаду. | can't reach {label} ({line}) — internet is up, moving on to the next source. | music_dl.rs:592 — лог<br>lowercase, без ограничений<br>Сетевая ошибка одного источника при живом интернете: мёртвый узел/шлюз, источник помечен проваленным, перебор продолжается; {label} — подпись источника. |
| casc.dl.net.broken | Связь оборвалась ({}) — жду и продолжу с этого трека. | connection lost ({}) — waiting to resume from this track. | music_dl.rs:859 — лог<br>lowercase, без ограничений<br>Обрыв во время трека (например, переключили VPN): трек не пропускается, а повторяется после ожидания сети; {0} — первая строка ошибки. |
| casc.dl.net.http_retry | «{}»: сервер не ответил ({}) — повторю через {wait} с. | «{}»: server didn't respond ({}) — retrying in {wait} s. | music_dl.rs:1081 — лог<br>lowercase, без ограничений<br>5xx/таймаут ответа (у VK бывает 504): повтор запроса через 3/8 с вместо немедленного поиска замены. |
| casc.dl.net.sources_last_error | Последняя ошибка источников: {} | last source error: {} | music_dl.rs:2246 — лог<br>lowercase, без ограничений<br>Все источники перебраны; в журнал пишется последняя сетевая ошибка, затем трек завершается как «источники не отвечают». |
| casc.dl.pool.deezer_arl_rejected | Deezer: свой ARL не принят — {e} | Deezer: your ARL token was rejected — {e} | music_dl.rs:2402 — лог<br>lowercase, без ограничений<br>Личный ARL из настроек не прошёл валидацию в пуле Deezer; {e} — причина. |
| casc.dl.acc.login_fallback | С вашим аккаунтом не открылось ({}) — пробую без входа. | couldn't access with your account ({}) — trying without signing in. | music_dl.rs:4192 — лог<br>lowercase, без ограничений<br>Запрос с куками аккаунта (YouTube/SoundCloud) не удался — повтор без входа; {0} — первая строка ошибки. |
| casc.dl.p2p.ffmpeg_link | P2P → FFmpeg ({}): {} | P2P → FFmpeg ({}): {} | music_dl.rs:3568 — лог<br>lowercase, без ограничений<br>FLAC из Soulseek/трекеров идёт потоком в FFmpeg; {0} — провайдер, {1} — URL потока. |
| casc.dl.p2p.progress | P2P → FFmpeg: {} | P2P → FFmpeg: {} | music_dl.rs:3677, 3689 — статус (p.message)<br>короткая строка статуса карточки<br>Прогресс конвертации P2P-потока в FLAC; {0} — трек. |

### Hi-Res турнир и проверка бит

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.dl.hires.progress | Турнир Hi-Res, {label}: {} | Hi-Res shootout, {label}: {} | music_dl.rs:4719 — статус (p.message)<br>короткая строка статуса карточки<br>Пресет «hi-res»: опрашивается очередной источник турнира 24-bit; {label} — подпись источника. |
| casc.dl.skip.tournament_worse | у турнира уже есть кандидат не хуже | shootout already has an equal or better candidate | music_dl.rs:4716 — причина пропуска<br>короткая причина (одна строка, карточка каскада)<br>Ранг ≥2 уже получен — источники, почти всегда отдающие 16/44.1, пропускаются ради шансов на ранг 4. |
| casc.dl.hires.beaten | «{}»: {label} — {text} (ранг {rank}), но уже есть кандидат ранга {keep} — удаляю. | «{}»: {label} — {text} (rank {rank}), already have rank {keep} — deleting this copy. | music_dl.rs:4736 — лог<br>lowercase, без ограничений<br>Кандидат турнира хуже текущего лучшего; {text} — описание качества, подставляются ранги кандидата и лидера. |
| casc.dl.hires.quality_lower | качество ниже: {text} | lower quality: {text} | music_dl.rs:4739 — причина отказа каскада<br>короткая причина (одна строка, карточка каскада)<br>Причина отказа источника турнира: скачанный файл уступает лидеру по разрядности/частоте. |
| casc.dl.hires.best | «{}»: {label} — {text} (ранг {rank}) — лучший кандидат пока. | «{}»: {label} — {text} (rank {rank}) — best candidate so far. | music_dl.rs:4749 — лог<br>lowercase, без ограничений<br>Новый лидер турнира; {text} — описание качества (например «24-bit / 96 kHz»). |
| casc.dl.hires.candidate | кандидат: {text} | candidate: {text} | music_dl.rs:4752 — причина успеха каскада<br>короткая причина (одна строка, карточка каскада)<br>Источник дал текущего лидера турнира; {text} — описание качества. |
| casc.dl.hires.winner | «{}» — победил в турнире Hi-Res: {} ({text}). | «{}» — Hi-Res shootout winner: {} ({text}). | music_dl.rs:4779 — лог<br>lowercase, без ограничений<br>Итог турнира: {1} — источник-победитель, {text} — его качество. |
| casc.dl.hires.fallback_lossy | Турнир Hi-Res не нашёл честный FLAC — беру лучший lossy без апконверта. | Hi-Res shootout found no genuine FLAC — using best lossy with no upconversion. | music_dl.rs:4791 — лог<br>lowercase, без ограничений<br>Турнир пуст, а пользователь выбрал «лучший lossy» — каскад lossy-источников без апскейла. |
| casc.dl.high.no_flac | Честный FLAC не нашёлся: {} | no genuine FLAC found: {} | music_dl.rs:1392 — лог<br>lowercase, без ограничений<br>Пресет «высокий»: FLAC-эшелоны не сработали; {0} — причина. |
| casc.dl.high.fallback_lossy | Честный FLAC не нашёлся ({}) — беру лучший lossy без апконверта. | no genuine FLAC found ({}) — using best lossy with no upconversion. | music_dl.rs:1397 — лог<br>lowercase, без ограничений<br>Политика no_flac_action = BestLossy: после провала FLAC запускается lossy-каскад; {0} — причина. |

### Анти-фейк и отпечаток

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.dl.antifake.progress | Проверяю спектр: {} | checking spectrum: {} | music_dl.rs:3844 — статус (p.message)<br>короткая строка статуса карточки<br>Спектральная проверка lossless-кандидата (анти-фейк) перед приёмкой. |
| casc.dl.antifake.skipped | пропуск фейкового FLAC (апскейл из lossy): {source} | skipping fake lossless (upscaled from lossy): {source} | music_dl.rs:3850 — лог<br>lowercase, без ограничений<br>Спектр выдал фейковый FLAC; {source} — подпись источника файла («Bandcamp», «Hi-Res шлюз», «Яндекс Музыка»…). |
| casc.dl.antifake.src_hires | Hi-Res шлюз | Hi-Res gateway | music_dl.rs:1703 — подпись источника (значение {source} строки 3850)<br>подпись источника в журнале<br>Имя источника, передаваемое в анти-фейк для Hi-Res-кандидатов. |
| casc.dl.antifake.error | Проверку спектра не удалось сделать ({m}) — оставляю файл. | spectrum check failed ({m}) — keeping the file. | music_dl.rs:3858 — лог<br>lowercase, без ограничений<br>Анализ спектра упал — файл принимается без вердикта; {m} — ошибка. |
| casc.dl.fp.progress_sample | Беру образец звука: {} | fetching audio preview: {} | music_dl.rs:3447 — статус (p.message)<br>короткая строка статуса карточки<br>Построение эталона для сверки (первый кандидат каскада): превью сервиса → Deezer/iTunes → нативный поток. |
| casc.dl.fp.progress_compare | Сверяю по звуку: {} | checking audio match: {} | music_dl.rs:3455 — статус (p.message)<br>короткая строка статуса карточки<br>Сравнение кандидата с эталоном по акустическому отпечатку. |
| casc.dl.fp.mismatch_candidate | «{}»: на {label} нашёлся «{ct}», но звук не совпал с оригиналом (сходство {:.0}%{}) — ищу дальше. | «{}»: {label} returned «{ct}», but the audio didn't match the original (similarity {:.0}%{}) — still looking. | music_dl.rs:2111 — лог<br>lowercase, без ограничений<br>Кандидат yt-dlp-цикла по звуку не тот трек; {ct} — название кандидата, {:.0} — процент сходства, {} — приписка «, эталон …». |
| casc.dl.fp.mismatch_track | «{}»: на {label} нашёлся трек, но звук не совпал с оригиналом (сходство {:.0}%{}) — ищу дальше. | «{}»: found a track on {label}, but the audio didn't match the original (similarity {:.0}%{}) — still looking. | music_dl.rs:3489 — лог<br>lowercase, без ограничений<br>Вариант того же сообщения для прямых источников (Deezer/Hi-Res/NetEase/Звук/P2P) через sample_check. |
| casc.dl.fp.mismatch_khinsider | «{}»: на KHInsider нашёлся {}, но звук не совпал с оригиналом (сходство {:.0}%) — ищу дальше. | «{}»: found {} on KHInsider, but the audio didn't match the original (similarity {:.0}%) — still looking. | music_dl.rs:2816 — лог<br>lowercase, без ограничений<br>Вариант для KHInsider; {1} — расширение файла (flac/mp3). |
| casc.dl.fp.mismatch_ia | «{}»: на Internet Archive нашёлся {}, но звук не совпал с оригиналом (сходство {:.0}%) — ищу дальше. | «{}»: found {} on Internet Archive, but the audio didn't match the original (similarity {:.0}%) — still looking. | music_dl.rs:3078 — лог<br>lowercase, без ограничений<br>Вариант для Internet Archive; {1} — расширение файла (flac/wav). |
| casc.dl.fp.similarity_ok | , звук совпал с оригиналом на {:.0}%{} | , audio matched the original at {:.0}%{} | music_dl.rs:2131, 3508 — лог (приписка к «взял с …»)<br>lowercase, без ограничений<br>Успешная сверка: дописывается к строке успеха; {:.0} — процент, {} — « (эталон Deezer)» и т.п. |
| casc.dl.fp.ref_spotify | эталон Spotify | Spotify reference | music_dl.rs:94, 2540 — подпись эталона (журнал сверки)<br>lowercase, без ограничений<br>Источник эталона: отрывок/preview самого Spotify; подставляется в приписки сверки. |
| casc.dl.fp.ref_bandcamp | эталон Bandcamp | Bandcamp reference | music_dl.rs:96 — подпись эталона (журнал сверки)<br>lowercase, без ограничений<br>Эталон из preview трека Bandcamp. |
| casc.dl.fp.ref_service | эталон сервиса | source reference | music_dl.rs:98, 2556 — подпись эталона (журнал сверки)<br>lowercase, без ограничений<br>Эталон из нативного потока исходного сервиса (шаг 3 каскада эталонов). |
| casc.dl.fp.ref_deezer | эталон Deezer | Deezer reference | music_dl.rs:2547 — подпись эталона (журнал сверки)<br>lowercase, без ограничений<br>Эталон из preview каталога Deezer. |
| casc.dl.fp.ref_itunes | эталон iTunes | iTunes reference | music_dl.rs:2552 — подпись эталона (журнал сверки)<br>lowercase, без ограничений<br>Эталон из preview каталога iTunes. |

### Теги, обложки, файлы

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.dl.tags.progress | Вшиваю теги: {} | embedding tags: {} | music_dl.rs:3952 — статус (p.message)<br>короткая строка статуса карточки<br>Пост-обработка прямого файла (IA/KHInsider/Bandcamp/WAV): ffmpeg вписывает теги и обложку со стрим-копией аудио. |
| casc.dl.tags.append_progress | Дописываю теги: {} | filling in tags: {} | music_dl.rs:4024 — статус (p.message)<br>короткая строка статуса карточки<br>У скачанного FLAC пустые базовые теги TITLE/ARTIST — дописываются из трека. |
| casc.dl.tags.cover_failed | {from}: обложку скачать не удалось ({e}) — без неё. | {from}: couldn't download cover art ({e}) — continuing without it. | music_dl.rs:3946 — лог<br>lowercase, без ограничений<br>Обложка не скачалась — файл принимается без неё; {from} — источник. |
| casc.dl.tags.written_not_replaced | {from}: теги вписаны, но файл не заменить ({e}). | {from}: tags written, but couldn't replace the file ({e}). | music_dl.rs:3967 — лог<br>lowercase, без ограничений<br>Временный файл с тегами готов, но переименовать его поверх оригинала не удалось. |
| casc.dl.tags.failed | {from}: теги вписать не удалось{} — файл оставлен как есть. | {from}: couldn't write tags{} — kept the original file. | music_dl.rs:3981 — лог<br>lowercase, без ограничений<br>ffmpeg не смог вписать теги; хвост {} — последняя строка stderr (скачивание не падает). |
| casc.dl.tags.appended_not_replaced | {from}: теги дописаны, но файл не заменить ({e}). | {from}: filled in tags, but couldn't replace the file ({e}). | music_dl.rs:4052 — лог<br>lowercase, без ограничений<br>То же для дописывания пустых тегов FLAC. |
| casc.dl.tags.append_failed | {from}: пустые теги дописать не удалось — файл оставлен как есть. | {from}: couldn't fill in missing tags — kept the original file. | music_dl.rs:4057 — лог<br>lowercase, без ограничений<br>Дописывание тегов упало — файл остаётся без тегов, скачивание не роняется. |
| casc.dl.lyrics.progress | Ищу текст: {} | looking up lyrics: {} | music_dl.rs:4248 — статус (p.message)<br>короткая строка статуса карточки<br>Поиск текста песни в LRCLIB перед скачиванием (yt-dlp впишет его в тег). |
| casc.dl.lyrics.found | Текст песни найден{} | lyrics found{} | music_dl.rs:4258 — лог<br>lowercase, без ограничений<br>LRCLIB вернул текст; хвост {} — уточнение из следующей строки. |
| casc.dl.lyrics.timed |  (с таймингом — .lrc рядом) |  (synced — .lrc saved alongside track) | music_dl.rs:4260 — лог (хвост строки 4258)<br>lowercase, без ограничений<br>Хвост предыдущей строки: найден синхронизированный текст, .lrc кладётся рядом с треком. |
| casc.dl.lyrics.found_netease | Текст песни найден на NetEase (с таймингом — .lrc рядом) | lyrics found on NetEase (synced — .lrc saved alongside track) | music_dl.rs:4272 — лог<br>lowercase, без ограничений<br>LRCLIB пуст — запасной синхронизированный текст получен с NetEase. |
| casc.dl.lyrics.found_direct | {from}: текст песни найден (.lrc рядом). | {from}: lyrics found (.lrc saved alongside track). | music_dl.rs:4000 — лог<br>lowercase, без ограничений<br>Текст для файла прямого источника (IA/KHInsider/Bandcamp) — .lrc рядом с треком. |
| casc.dl.remux.progress | Собираю FLAC из MP4: {} | extracting FLAC from MP4: {} | music_dl.rs:3808 — статус (p.message)<br>короткая строка статуса карточки<br>FLAC, спрятанный Яндексом в контейнерe MP4/M4A, пересобирается в обычный .flac без перекодирования. |
| casc.dl.remux.done | FLAC из MP4 собран: {} | extracted FLAC from MP4: {} | music_dl.rs:3812 — лог<br>lowercase, без ограничений<br>Ремукс успешен; {0} — путь готового .flac. |
| casc.dl.remux.failed | FLAC из MP4 собрать не удалось ({m}) — файл оставлен как есть. | couldn't extract FLAC from MP4 ({m}) — kept the original file. | music_dl.rs:3817 — лог<br>lowercase, без ограничений<br>Ремукс не удался — исходный MP4/M4A остаётся; {m} — ошибка. |
| casc.dl.wav.progress | Перекодирую WAV → FLAC: {} | converting WAV → FLAC: {} | music_dl.rs:3880 — статус (p.message)<br>короткая строка статуса карточки<br>Резервный WAV из раздачи перекодируется в FLAC при формате «flac». |
| casc.dl.wav.done | Перекодировал WAV → FLAC: {} | converted WAV → FLAC: {} | music_dl.rs:3909 — лог<br>lowercase, без ограничений<br>Перекодирование успешно; {0} — путь .flac. |
| casc.dl.file.dir_replaced | _из других мест | _из других мест | music_dl.rs:18 — имя подпапки (константа REPLACED_DIR)<br>имя папки на диске<br>Подпапка для замен, когда включена настройка «замены — в отдельную папку». |
| casc.dl.file.note_copy | копия уже скачанного | copy of an existing download | music_dl.rs:793 — подпись файла («_откуда скачано.txt»)<br>строка в файле «_откуда скачано.txt»<br>Трек скопирован из другой папки «Музыка» вместо скачивания; в файле-журнале указывается оригинальный путь. |
| casc.dl.file.from_replacement | {label} (замена) | {label} (replacement) | music_dl.rs:2143 — подпись файла («_откуда скачано.txt»)<br>строка в файле «_откуда скачано.txt»<br>Трек взят с сервиса, отличного от исходного (замена); {label} — подпись источника. |
| casc.dl.file.from_yandex | Яндекс Музыка ({codec}) | Yandex Music ({codec}) | music_dl.rs:3785 — подпись файла («_откуда скачано.txt»)<br>строка в файле «_откуда скачано.txt»<br>История «откуда скачано» для прямой загрузки Яндекса; {codec} — кодек потока. |
| casc.dl.file.progress_download | Скачиваю: {} | downloading: {} | music_dl.rs:4335 — статус (p.message)<br>короткая строка статуса карточки<br>Непосредственно загрузка аудио через yt-dlp по info-json. |
| casc.dl.file.progress_khinsider | Скачиваю с KHInsider: {} | downloading from KHInsider: {} | music_dl.rs:2808 — статус (p.message)<br>короткая строка статуса карточки<br>Загрузка файла со страницы трека KHInsider. |
| casc.dl.file.progress_hitmoz | Скачиваю с Hitmoz: {} | downloading from Hitmoz: {} | music_dl.rs:2865 — статус (p.message)<br>короткая строка статуса карточки<br>Загрузка MP3 с зеркала Hitmoz. |
| casc.dl.file.progress_ia | Скачиваю с Internet Archive: {} | downloading from Internet Archive: {} | music_dl.rs:3050, 3126 — статус (p.message)<br>короткая строка статуса карточки<br>Загрузка файла/раздачи с archive.org. |
| casc.dl.log.track_path | Трек: {} | track: {} | music_dl.rs:4358 — лог<br>lowercase, без ограничений<br>yt-dlp сохранил файл; {0} — путь итогового аудиофайла. |

### Прочее

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.dl.summary.sub_saved | Подписка «{}»: запомнил {} трек(ов) — дальше буду качать только новые. | subscription «{}»: recorded {} track(s) — only new tracks will download. | music_dl.rs:678 — лог + итоговый статус (p.message)<br>lowercase, без ограничений<br>Первый прогон подписки на плейлист: ключи треков записаны в архив, скачивания нет. |
| casc.dl.summary.force_redownload | «скачивать заново» — скачаю треки заново, даже если они уже в папке. | «re-download» — downloading tracks again, even if they already exist in the folder. | music_dl.rs:707 — лог<br>lowercase, без ограничений<br>У ручной задачи включён флаг «скачивать заново» — архив игнорируется. |
| casc.dl.summary.skipped | Уже есть в этой папке: {skipped} — пропускаю. | already in this folder: {skipped} — skipping. | music_dl.rs:770 — лог<br>lowercase, без ограничений<br>Сколько треков найдено на диске в этой папке и не перекачивается. |
| casc.dl.summary.wrong_format | Не совпал формат файла: {wrong_format} — скачаю в новом формате. | file format mismatch: {wrong_format} — downloading in the new format. | music_dl.rs:774 — лог<br>lowercase, без ограничений<br>Файл есть, но в другом формате (opus на диске, просят flac) — перекачивается. |
| casc.dl.summary.copied | Уже скачаны в других папках: {} — скопировал сюда, не качая заново. | already downloaded in other folders: {} — copied here, no re-download needed. | music_dl.rs:779 — лог<br>lowercase, без ограничений<br>Трек нашёлся в другой папке «Музыка» и скопирован в текущую. |
| casc.dl.summary.error_track | Ошибка: не скачался «{}»: {} | error: couldn't download «{}»: {} | music_dl.rs:898 — лог<br>lowercase, без ограничений<br>Трек не скачан после всего каскада; {1} — первая строка последней ошибки. |
| casc.dl.summary.none_downloaded | Ни один трек не скачался: {} | no tracks downloaded: {} | music_dl.rs:942 — ошибка (fail)<br>lowercase, без ограничений<br>Все треки списка провалились; {0} — перечень названий треков через «; ». |
| casc.dl.summary.nothing_new | Новых треков нет — всё уже есть в этой папке. | no new tracks — they're all in this folder already. | music_dl.rs:947 — итоговый статус (p.message)<br>lowercase, без ограничений<br>Итог задачи: всё уже скачано, ничего нового не сделано. |
| casc.dl.summary.done | Готово: {} трек(ов) в {} | done: {} track(s) in {} | music_dl.rs:950 — итоговый статус (p.message)<br>lowercase, без ограничений<br>Итог задачи: сколько файлов скачано и куда; {1} — путь папки. |
| casc.dl.summary.earlier | , скачано раньше: {skipped} | , previously downloaded: {skipped} | music_dl.rs:956 — лог (хвост итога)<br>lowercase, без ограничений<br>Дописка к итогу: сколько треков уже было в папке. |
| casc.dl.summary.not_found_count | , не найдено: {} | , not found: {} | music_dl.rs:959 — лог (хвост итога)<br>lowercase, без ограничений<br>Дописка к итогу: сколько треков не нашлось ни в одном источнике. |
| casc.dl.summary.torrent_done | BitTorrent: {} файл(ов) в {} | BitTorrent: {} file(s) in {} | music_dl.rs:2366 — лог + итоговый статус<br>lowercase, без ограничений<br>Итог magnet-раздачи: сколько FLAC-файлов получено и куда. |
| casc.dl.progress.torrent_meta | Получаю метаданные раздачи… | loading torrent metadata… | music_dl.rs:2276 — статус (p.message)<br>короткая строка статуса карточки<br>Ожидание метаданных BitTorrent-раздачи перед выбором файлов. |
| casc.dl.label.yandex_music_dat | Яндекс Музыке | Yandex Music | music_dl.rs:132 — подпись источника (source_label)<br>подпись источника, падеж «на …»<br>Подпись для «Ищу на …» / «взял с …»: источник Яндекс Музыки в предложном падеже. |
| casc.dl.label.trackers_dat | трекерах | trackers | music_dl.rs:137 — подпись источника (source_label)<br>подпись источника, падеж «на …»<br>Подпись P2P-источника торрентов («Ищу на трекерах», «взял на трекерах»). |
| casc.dl.label.zvuk | Звук | Zvuk | music_dl.rs:143 — подпись источника (source_label)<br>подпись источника<br>Подпись сервиса «Звук» в каскаде, журнале и «_откуда скачано.txt». |
| casc.dl.label.yandex_music | Яндекс Музыка | Yandex Music | music_dl.rs:120, 1240 — подпись («_откуда скачано.txt», аргумент анти-фейка)<br>подпись источника<br>Название сервиса Яндекс Музыки: в site_of для журнала «откуда скачано» и как источник в анти-фейке. |
| casc.dl.label.site | сайт | source site | music_dl.rs:122 — подпись источника (site_of)<br>подпись источника<br>Fallback для журнала «откуда скачано»: хост не опознан ни под один сервис. |

## 6.2. Core jobs, video and link resolution

### rust/core/src/downloader.rs — планировщик задач/видео (ID: casc.job.*)

#### Запуск задачи, итоги и сводки

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.001 | Отменено | canceled | downloader.rs:74 — статус<br>статус задачи: коротко<br>Отображаемое имя ошибки `DlError::Cancelled`, когда причина пуста; показывается в очереди/журнале как итог задачи, которую отменили кнопкой «Отмена» |
| casc.job.002 | Получаю информацию… | getting info… | downloader.rs:392 — статус<br>статус очереди: коротко<br>Первый статус задачи (stage `info`) в момент старта: yt-dlp ещё запрашивает сведения о ссылке |
| casc.job.003 | Не удалось создать папку: {e} | couldn't create folder: {e} | downloader.rs:401 — причина отказа<br>причина отказа: первая строка<br>Не создалась папка загрузок в начале `run()`; в mix.rs:218 тот же текст с плейсхолдером `{err}` (папка для нарезанных треков) — одна строка на оба места |
| casc.job.010 | Ни одно видео не скачалось (подробности в журнале). | no videos downloaded (see log for details). | downloader.rs:531 — причина отказа<br>причина отказа: первая строка<br>Конец задачи по плейлисту/каналу: все видео провалились, деталей нет |
| casc.job.011 | Новых видео нет — всё уже скачано раньше. | no new videos — everything was already downloaded. | downloader.rs:534 — итог<br>лог: lowercase, без ограничений<br>Задача завершена, архив отфильтровал все записи (нечего качать) |
| casc.job.012 | Готово: {} файл(ов) | done: {} file(s) | downloader.rs:536 — итог<br>лог: lowercase, без ограничений<br>Успешное завершение: сколько итоговых файлов получено (счётное слово «файл(ов)» сохраняется) |
| casc.job.013 | , ошибок: {} (см. журнал) | , errors: {} (see log.) | downloader.rs:539 — итог<br>лог: lowercase, без ограничений<br>Дописывается в конец строки «Готово: …», если были ошибки при видео из списка |
| casc.job.014 | {msg} · видео в ссылке: {n} | {msg} · videos in link: {n} | downloader.rs:542 — итог<br>лог: lowercase, без ограничений<br>Журнальная сводка для плейлиста/канала: итог + сколько видео было в ссылке |
| casc.job.015 | Ошибка: {id}: {first} | error: {id}: {first} | downloader.rs:568 — лог<br>лог: lowercase, без ограничений<br>Журнал: ошибка одного видео (id видео + первая строка сообщения yt-dlp) |

#### Плейлист, подписки и архив

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.004 | «{}» значился в архиве, но файла на диске больше нет — скачаю заново. | «{}» was in the archive, but the file is gone — downloading it again. | downloader.rs:280 — лог<br>лог: lowercase, без ограничений<br>Видео есть в `.ytdl_archive.txt`, но файл удалён с диска — запись признаётся мёртвой и видео качается повторно |
| casc.job.005 | Подписка «{}»: запомнил {} видео — дальше буду качать только новые. | subscription «{}»: recorded {} videos — only new videos will download. | downloader.rs:449 — статус + лог<br>лог: lowercase, без ограничений<br>Первый фоновый прогон подписки (`seed_only`): всё существующее заносится в архив, статус задачи становится `done` |
| casc.job.006 | Плейлист «{}»: {n} видео{} | playlist «{}»: {n} videos{} | downloader.rs:466 — лог<br>лог: lowercase, без ограничений<br>Заголовок записи в журнале: название плейлиста и число видео; третий `{}` раскрывается строкой casc.job.007 |
| casc.job.007 |  (скачано раньше: {}) |  (previously downloaded: {}) | downloader.rs:469 — лог<br>лог: lowercase, без ограничений<br>Дописывается к «Плейлист «…»: N видео…», если часть видео уже в архиве (в начале строки один пробел) |
| casc.job.008 | YouTube временно отказал (403): {} — повторю в конце. | YouTube temporarily blocked the request (403): {} — retrying at the end. | downloader.rs:493 — лог<br>лог: lowercase, без ограничений<br>Видео в плейлисте упало с HTTP 403 — id запоминается и повторяется после основного прохода |
| casc.job.009 | Повтор после 403 ({} видео) через 30 с… | retrying after 403 ({} videos) in 30 s… | downloader.rs:510 — статус + лог<br>статус очереди: коротко<br>Пауза 30 с и повторная попытка видео, на которые YouTube ответил 403 |
| casc.job.025 | Пропускаю (старше {} дн.): {title} | skipping (older than {} d.): {title} | downloader.rs:815 — лог<br>лог: lowercase, без ограничений<br>Подписка с лимитом возраста («не старше N дней»): видео старше порога пропускается и запоминается в архиве |

#### Прокси, VPN и сеть

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.016 | Связь через VPN/прокси пропала — дождусь её и повторю это видео. | VPN/proxy connection dropped — waiting to retry this video. | downloader.rs:600 — лог<br>лог: lowercase, без ограничений<br>yt-dlp упал из-за прокси, а прокси не отвечает: ждать связи и заново качать то же видео |
| casc.job.017 | Связь оборвалась ({}) — жду и продолжу это видео. | connection lost ({}) — waiting to resume this video. | downloader.rs:608 — лог<br>лог: lowercase, без ограничений<br>Сетевая ошибка посреди загрузки: докачка `.part`-файла после возврата связи; `{}` — первая строка ошибки |
| casc.job.018 | {} — жду, пока он заработает (Отменить — остановить)… | {} — waiting to reconnect, then resuming (cancel — stop waiting)… | downloader.rs:633 — статус + лог<br>статус очереди: коротко<br>Прокси/VPN указан, но не отвечает: описание прокси + ожидание его возврата; отмена доступна в этот момент |
| casc.job.019 | Внимание: {} | caution: {} | downloader.rs:636, downloader.rs:667 — лог<br>лог: lowercase, без ограничений<br>Журнальный префикс перед статусами ожидания прокси/сети (сам текст статуса выводится следом) |
| casc.job.020 | VPN/прокси снова отвечает — продолжаю. | VPN/proxy is responding again — resuming. | downloader.rs:649 — лог<br>лог: lowercase, без ограничений<br>Прокси ожил после ожидания — загрузка продолжается |
| casc.job.021 | Нет связи (переключается VPN?) — жду и продолжу с того же места… | no connection (VPN switching?) — waiting to resume where it stopped… | downloader.rs:663 — статус + лог<br>статус очереди: коротко<br>Интернет пропал совсем (переключение VPN, обрыв сети): пауза до появления связи, докачка с того же места |
| casc.job.022 | Связь вернулась — продолжаю. | connection restored — resuming. | downloader.rs:675 — лог<br>лог: lowercase, без ограничений<br>Интернет снова есть после `wait_online` |

#### Список ссылок и одно видео

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.023 | Предупреждение: пропускаю {url}: {} | warning: skipping {url}: {} | downloader.rs:750 — лог<br>лог: lowercase, без ограничений<br>Вложенный плейлист/вкладка канала не развернулась — пропуск ссылки; `{}` — первая строка ошибки |
| casc.job.024 | Получаю сведения о видео {}… | getting info for video {}… | downloader.rs:797 — статус<br>статус очереди: коротко<br>Статус перед запросом `yt-dlp -j` для конкретного видео (id в `{}`) |
| casc.job.026 |  (фрагмент {}–{}) |  (clip {}–{}) | downloader.rs:847 — подпись в имени файла<br>имя файла: без / \ : * ? " < > \|<br>Добавка к имени файла при скачивании отрезка («фрагмент»): время начала–конца, «:» заменяется на «-» |
| casc.job.027 | Не удалось записать временный файл: {err} | couldn't write the temporary file: {err} | downloader.rs:875 — причина отказа<br>причина отказа: первая строка<br>Не записался временный `.vgd.info.json` в `.parts` перед скачиванием |
| casc.job.028 | Ошибка: обработка {name}: {} | error: processing {name}: {} | downloader.rs:899 — лог<br>лог: lowercase, без ограничений<br>Видео скачано, но постобработка (fps/субтитры/копия для монтажа) упала; файл сохранён |
| casc.job.029 | — главы | — chapters | downloader.rs:988 — подпись в имени папки<br>имя папки: без / \ : * ? " < > \|<br>Часть шаблона yt-dlp для разбивки по главам: папка «<видео> — главы» рядом с полным видео |

#### Скачивание и прогресс в карточке

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.030 | Начинаю загрузку… | starting download… | downloader.rs:1006 — статус<br>статус очереди: коротко<br>Статус в момент запуска yt-dlp с готовыми сведениями |
| casc.job.031 | yt-dlp завершился с ошибкой | yt-dlp exited with an error | downloader.rs:1022, downloader.rs:1543 — причина отказа<br>причина отказа: первая строка<br>Запасная причина, когда процесс yt-dlp упал без строки `ERROR:` |
| casc.job.032 | Файл не найден после загрузки: {p} | file not found after download: {p} | downloader.rs:1027 — причина отказа<br>причина отказа: первая строка<br>yt-dlp отчитался о файле, но на диске его нет |
| casc.job.033 | yt-dlp не сообщил, куда сохранил файл | yt-dlp didn't report the output path, so the file couldn't be located | downloader.rs:1032 — причина отказа<br>причина отказа: первая строка<br>В выводе нет строки `after_move` с итоговым путём |
| casc.job.034 | {}/с | {}/s | downloader.rs:1054 — подпись прогресса<br>подпись: коротко<br>Скорость загрузки в карточке: «байты/с» (суффикс «/с») |
| casc.job.035 | Звук | audio | downloader.rs:1061 — подпись прогресса<br>подпись: коротко<br>Первое слово строки прогресса, когда качается аудиодорожка: «Звук {формат} · {размер}» |
| casc.job.036 | Видео | video | downloader.rs:1063 — подпись прогресса<br>подпись: коротко<br>Первое слово строки прогресса, когда качается видеодорожка: «Видео {формат} · {размер}» |
| casc.job.037 | Склеиваю видео и звук… | merging video and audio… | downloader.rs:1078 — статус<br>статус очереди: коротко<br>Стадия `merge` после скачивания дорожек (ffmpeg их склеивает) |
| casc.job.038 | Скачано: {} | downloaded: {} | downloader.rs:1089 — лог<br>лог: lowercase, без ограничений<br>Журнал: готовый файл (путь), когда описания форматов нет |
| casc.job.039 | Скачано: {}  [{desc}] | downloaded: {}  [{desc}] | downloader.rs:1091 — лог<br>лог: lowercase, без ограничений<br>Журнал: готовый файл + параметры в квадратных скобках (разрешение, fps, кодеки); перед `[` два пробела |

#### Доработка видео: fps, перекодирование, источник

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.040 | Ошибка: перекодирование, оставил оригинал: {} | error: re-encoding failed, original kept: {} | downloader.rs:1137 — лог<br>лог: lowercase, без ограничений<br>Режим «вместо оригинала»: пересборка не удалась, MKV-оригинал оставлен на диске |
| casc.job.041 | Ошибка: пересчёт fps: {} | error: frame rate conversion: {} | downloader.rs:1178 — лог<br>лог: lowercase, без ограничений<br>Пересчёт частоты кадров не удался — видео остаётся с исходным fps |
| casc.job.048 | Перекодирую: {label} | encoding: {label} | downloader.rs:1426 — статус<br>статус очереди: коротко<br>Стадия `edit` для копии для монтажа; `{label}` — название формата («ProRes», «H.264», «{fps} -> {fps} fps») |
| casc.job.049 | Перекодирую: {} ({label}) | encoding: {} ({label}) | downloader.rs:1429 — лог<br>лог: lowercase, без ограничений<br>Журнал: имя итогового файла копии для монтажа и формат |
| casc.job.050 | ffmpeg завершился с ошибкой:\n{} | ffmpeg exited with an error:\n{} | downloader.rs:1479 — причина отказа<br>причина отказа: первая строка; `\n` внутри строки<br>ffmpeg не смог сделать копию для монтажа: причина + хвост его вывода |
| casc.job.042 | сайт | source site | downloader.rs:1196 — подпись<br>подпись: одно слово<br>Запасное название сайта в «_откуда скачано.txt», когда yt-dlp не отдал имя экстрактора |

#### Субтитры

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.043 | Субтитры: нет дорожек {} (автоперевод не берём). | subtitles: no {} tracks (auto-translated subtitles are skipped). | downloader.rs:1236 — лог<br>лог: lowercase, без ограничений<br>Для выбранных языков субтитров на YouTube дорожек не оказалось; `{}` — список языков |
| casc.job.044 | Субтитры… | subtitles… | downloader.rs:1250 — статус<br>статус очереди: коротко<br>Стадия `subs`: отдельный проход yt-dlp за субтитрами |
| casc.job.045 | Субтитры: YouTube временно ограничил запросы (429), видео сохранено. | subtitles: YouTube temporarily rate-limited requests (429), video saved. | downloader.rs:1277 — лог<br>лог: lowercase, без ограничений<br>yt-dlp ответил 429 при скачивании субтитров — само видео уже сохранено |
| casc.job.046 | Субтитры: не скачались (YouTube мог временно ограничить запросы; видео сохранено). | subtitles: download failed (YouTube may have rate-limited requests; video saved). | downloader.rs:1316 — лог<br>лог: lowercase, без ограничений<br>После прохода новых `.srt` не появилось |
| casc.job.047 | Субтитры: {} | subtitles: {} | downloader.rs:1318 — лог<br>лог: lowercase, без ограничений<br>Журнал: какие языки субтитров скачаны (список через запятую) |

#### yt-dlp, куки и запуск процессов

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.051 | Видео требует входа в аккаунт — повторяю с куки браузера. | this video requires sign-in — retrying with browser cookies. | downloader.rs:1549 — лог<br>лог: lowercase, без ограничений<br>yt-dlp ответил ошибкой входа/возрастного ограничения — повтор запроса с куки браузера |
| casc.job.052 | Внимание: куки из «{}» недоступны — дальше без куки ({}) | caution: cookies from «{}» unavailable — continuing without cookies ({}) | downloader.rs:1560 — лог<br>лог: lowercase, без ограничений<br>Куки выбранного браузера не читаются (браузер не установлен и т.п.) — больше не пробуем; `{}` — название браузера, `{}` — причина |
| casc.job.053 | Предупреждение: {m} | warning: {m} | downloader.rs:1619 — лог<br>лог: lowercase, без ограничений<br>Префикс журнала для нешумных предупреждений yt-dlp (`WARNING:` строки) |
| casc.job.054 | Не удалось запустить {}: {e} | couldn't start {}: {e} | downloader.rs:1650 — причина отказа<br>причина отказа: первая строка<br>Процесс (yt-dlp или ffmpeg) не запустился; `{}` — путь к исполняемому файлу |
| casc.job.055 | yt-dlp вернул непонятный ответ | yt-dlp returned an unexpected response | downloader.rs:1775 — причина отказа<br>причина отказа: первая строка<br>JSON сведений о видео не разобрался (`yt-dlp -j/-J`) |

#### «_откуда скачано.txt»

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.056 | _откуда скачано.txt | _откуда скачано.txt | downloader.rs:1915 — имя файла<br>имя файла: без / \ : * ? " < > \|<br>Имя файла-журнала источников, который пишется рядом с каждым скачанным видео/треком |
| casc.job.057 | Дата \| Файл \| Откуда \| Ссылка \| Что просили скачать | date \| file \| source \| link \| requested download | downloader.rs:1934 — заголовок файла<br>заголовок TSV: первая строка файла (перед ней BOM `\u{feff}`)<br>Шапка «_откуда скачано.txt»: столбцы даты, имени файла, источника, ссылки и исходной ссылки задачи |

#### Диск, «разложить скачанное», обновление yt-dlp

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.job.058 | На диске осталось {free:.1} ГБ (минимум {min}) — загрузка остановлена. | {free:.1} GB free (minimum {min}) — download stopped. | downloader.rs:2123 — причина отказа<br>причина отказа: первая строка<br>Проверка свободного места (`check_disk`) перед/во время загрузки: меньше минимума — задача остановлена |
| casc.job.059 | [{}–{} из {total}] Узнаю каналы и темы… | [{}–{} of {total}] looking up channels and categories… | downloader.rs:2144 — лог<br>лог: lowercase, без ограничений<br>«Разложить уже скачанное» (`fetch_infos`): прогресс пакетного запроса сведений по 25 видео |
| casc.job.060 | Не удалось запустить yt-dlp: {e} | couldn't start yt-dlp: {e} | downloader.rs:2171 — причина отказа<br>причина отказа: первая строка<br>Пакетный запрос сведений не смог запустить процесс |
| casc.job.061 | пропускаю: {} | skipping: {} | downloader.rs:2197 — лог<br>лог: lowercase, без ограничений; перед текстом 2 пробела (отступ)<br>Журнал: одно видео из пачки «разложить папку» не ответило — пропущено; `{}` — строка ошибки yt-dlp |
| casc.job.062 | не удалось скопировать yt-dlp: {e} | couldn't copy yt-dlp: {e} | downloader.rs:2324 — причина отказа<br>причина отказа: первая строка<br>Обновление yt-dlp: не получилось положить копию в `%APPDATA%\VeryGoodDownloader\bin` |
| casc.job.063 | yt-dlp.exe не найден | yt-dlp.exe not found | downloader.rs:2326 — причина отказа<br>причина отказа: первая строка<br>Обновление yt-dlp: исполняемого файла нет вовсе |
| casc.job.064 | Проверяю новую версию yt-dlp… | checking for a new yt-dlp version… | downloader.rs:2330, downloader.rs:2364 — лог<br>лог: lowercase, без ограничений<br>Начало обновления yt-dlp (`-U`); встречается в обеих ветках (копия и обновление на месте) |
| casc.job.065 | ошибка | error | downloader.rs:2345, downloader.rs:2379 — запасной текст<br>лог: lowercase, без ограничений<br>Последняя строка вывода `-U`, когда вывод пуст: подставляется в текст ошибки обновления |
| casc.job.066 | yt-dlp: {before} → {after} | yt-dlp: {before} → {after} | downloader.rs:2354, downloader.rs:2384 — лог<br>лог: lowercase, без ограничений<br>Журнал: yt-dlp обновился, старая и новая версии через стрелку «→» |
| casc.job.067 | yt-dlp уже последней версии: {after} | yt-dlp is up to date: {after} | downloader.rs:2356, downloader.rs:2386 — лог<br>лог: lowercase, без ограничений<br>Обновление нечего менять: версия актуальна |

### rust/core/src/downloader/mix.rs — миксы/нарезка на треки (ID: casc.mix.*)

#### Таймкоды и запуск нарезки

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.mix.001 | Трек {} | track {} | mix.rs:77 — подпись в имени файла<br>имя файла: без / \ : * ? " < > \|<br>Название трека по умолчанию («Трек 1», «Трек 2»…), если у строки таймкодов в описании/комментарии нет названия |
| casc.mix.002 | Ищу таймкоды в комментариях… | looking for timestamps in comments… | mix.rs:160 — статус<br>статус очереди: коротко<br>Третий источник таймкодов: yt-dlp вытягивает комментарии YouTube, и программа ищет в них нумерацию треков |
| casc.mix.003 | главы YouTube | YouTube chapters | mix.rs:197 — подпись источника<br>подпись: вставляется в лог casc.mix.007 и casc.mix.015<br>Откуда взяты границы треков: главы, которые YouTube сам сделал из описания |
| casc.mix.004 | таймкоды в описании | description timestamps | mix.rs:201 — подпись источника<br>подпись: вставляется в лог casc.mix.007 и casc.mix.015<br>Границы треков найдены парсингом описания видео |
| casc.mix.005 | таймкоды в комментарии | comment timestamps | mix.rs:205 — подпись источника<br>подпись: вставляется в лог casc.mix.007 и casc.mix.015<br>Границы треков найдены в закреплённом/самом подробном комментарии |
| casc.mix.006 | в видео нет глав и таймкодов (ни в описании, ни в комментариях) — разбить не на что | no chapters or timestamps in the video (none in the description, none in the comments) — can't split it into tracks | mix.rs:208 — причина отказа<br>причина отказа: первая строка<br>Режим «Микс → треки»: все три источника границ не дали ничего |
| casc.mix.007 | «{title}»: {n} трек(ов), {origin}. | «{title}»: {n} track(s), {origin}. | mix.rs:211 — лог<br>лог: lowercase, без ограничений<br>Журнал: начало нарезки — название видео, число треков и источник границ ({origin} = casc.mix.003–005) |

#### Скачивание звука и резка

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.mix.008 | временный файл: {err} | temporary file: {err} | mix.rs:223 — причина отказа<br>причина отказа: первая строка<br>Не записался временный info-json для загрузки звука целиком |
| casc.mix.009 | Скачиваю звук целиком… | downloading the full audio… | mix.rs:244 — статус<br>статус очереди: коротко<br>Стадия `audio`: одно скачивание всей аудиодорожки, из которой потом режутся треки |
| casc.mix.010 | звук не скачался | audio download failed | mix.rs:264 — причина отказа<br>причина отказа: первая строка<br>yt-dlp не отдал итоговый аудиофайл — нарезать нечего |
| casc.mix.011 | «{title}»: исходная дорожка lossy ({src_codec}) — нарезаю без апконверта в FLAC. | «{title}»: source audio is lossy ({src_codec}) — splitting without converting to FLAC. | mix.rs:284 — лог<br>лог: lowercase, без ограничений<br>Просили FLAC, но исходник lossy — треки пишутся в родном контейнере без потери качества перекодированием |
| casc.mix.012 | Режу на треки: {track} | splitting track: {track} | mix.rs:323 — статус<br>статус очереди: коротко<br>Стадия `edit`: ffmpeg вырезает очередной трек (название в `{track}`) |

#### Итоги нарезки

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.mix.013 | Ошибка: трек «{track}» не вырезался: {} | error: couldn't cut track «{track}»: {} | mix.rs:378 — лог<br>лог: lowercase, без ограничений<br>ffmpeg не создал файл трека; `{}` — хвост вывода ffmpeg |
| casc.mix.014 | Трек: {} | track: {} | mix.rs:384 — лог<br>лог: lowercase, без ограничений<br>Журнал: готовый файл нарезанного трека (путь) |
| casc.mix.015 | YouTube ({origin}) | YouTube ({origin}) | mix.rs:391 — подпись источника<br>подпись: колонка «Откуда» в _откуда скачано.txt<br>Значение для файла «_откуда скачано.txt» у нарезанных треков; `{origin}` = casc.mix.003–005 |
| casc.mix.016 | ни один трек не вырезался (подробности в журнале) | couldn't cut any tracks (see log for details) | mix.rs:408 — причина отказа<br>причина отказа: первая строка<br>Нарезка закончилась без единого файла |
| casc.mix.017 | Готово: {done} из {n} трек(ов) в {} | done: {done} of {n} track(s) in {} | mix.rs:411 — лог<br>лог: lowercase, без ограничений<br>Итог нарезки: сколько треков создано, сколько заявлено и папка результата |

### rust/core/src/music.rs — разбор музыкальных ссылок (ID: casc.music.*)

#### Названия платформ, типов списков и служебные подписи

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.001 | Поиск | search | music.rs:408 — название источника<br>название сервиса: одно слово<br>`service` у списка, найденного по текстовой строке «исполнитель — название» (не по ссылке); попадает в подписи очереди и «_откуда скачано.txt» |
| casc.music.002 | Яндекс Музыка | Yandex Music | music.rs:1175, music.rs:1192, music.rs:1222, music.rs:1262 — название платформы<br>название платформы<br>`service` для трека/альбома/артиста/плейлиста, разобранного по ссылке music.yandex.* |
| casc.music.003 | Звук | Zvuk | music.rs:2525 — название платформы<br>название платформы (таблица OTHER_MUSIC)<br>Человекочитаемое имя сервиса zvuk.com для сообщений и ошибок |
| casc.music.004 | МТС Музыка | MTS Music | music.rs:2532 — название платформы<br>название платформы (таблица OTHER_MUSIC)<br>Человекочитаемое имя сервиса music.mts.ru для сообщений и ошибок |
| casc.music.005 | Дискография | discography | music.rs:2092 — название источника<br>название сервиса: одно слово<br>`service` списка, собранного как дискография исполнителя (каждый альбом в своей папке) |
| casc.music.006 | Музыка | Music | music.rs:2514 — имя папки<br>имя папки: без / \ : * ? " < > \|<br>Подпапка по умолчанию для музыки: `<папка загрузок>\Музыка`, если не задан свой `music_out_dir` |
| casc.music.007 | {} — популярное | {} — top tracks | music.rs:2015 — название списка<br>название: вставка имени исполнителя<br>Название задачи в очереди для «популярные треки исполнителя» (окно дискографии, `#vgd-top`): «Исполнитель — популярное» |
| casc.music.008 | {} · {} · треков: {} | {} · {} · tracks: {} | music.rs:2106 — название задачи<br>название очереди: коротко<br>Заголовок списка расширения вместо `vgdlist:C:\…`: «плейлист · VK · 25 треков» |

#### VK

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.009 | Войдите в VK: «Настройки → Аккаунты → войти в VK». | sign in to VK: «settings → accounts → vk sign-in». | music.rs:277 — подсказка (Android)<br>подсказка: полный путь меню<br>Часть подсказки-переменной `{how}` для Android: как войти в VK в настройках приложения |
| casc.music.010 | Войдите в VK («Настройки → Музыка → войти в VK») или откройте плейлист в браузере, где вы вошли в VK, и нажмите кнопку «скачать плейлист» расширения Very Good Downloader. | sign in to VK («settings → music → vk sign-in») or open the playlist in your browser, where you're already signed in to VK, and click «download playlist» in the Very Good Downloader extension. | music.rs:279–280 — подсказка (ПК)<br>подсказка: полный путь меню и кнопки<br>Часть подсказки-переменной `{how}` для ПК: два способа получить плейлист VK |
| casc.music.011 | VK отдаёт плейлисты только после входа в аккаунт. {how} | VK playlists require sign-in. {how} | music.rs:284 — причина отказа<br>причина отказа: первая строка<br>Ссылка VK без id аудио (плейлист) без входа не разбирается; `{how}` = casc.music.009/010 |
| casc.music.012 | VK не отдал этот трек (удалён или закрыт) — ищу по названию. | VK didn't provide this track (deleted or private) — searching by title. | music.rs:309 — лог<br>лог: lowercase, без ограничений<br>`audio.getById` со входом вернул пусто — трек ищется в каскаде по названию |
| casc.music.013 | VK: {e} — ищу по названию. | VK: {e} — searching by title. | music.rs:310 — лог<br>лог: lowercase, без ограничений<br>Запрос к VK со входом упал — трек ищется по названию; `{e}` — текст ошибки VK |
| casc.music.014 | VK без входа: нашёл название «{artist} — {title}», ищу на других сайтах. | VK without sign-in: found «{artist} — {title}», searching other sites. | music.rs:316 — лог<br>лог: lowercase, без ограничений<br>С og:title страницы трека снято название — далее каскад по названию |
| casc.music.015 | VK не показывает трек без входа в аккаунт, а название по ссылке узнать не удалось. {how} | VK doesn't show this track without sign-in, and the title couldn't be read from the link. {how} | music.rs:326 — причина отказа<br>причина отказа: первая строка<br>Ссылка на трек VK без входа: и звук, и название недоступны; `{how}` = casc.music.009/010 |

#### Поиск по названию

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.016 | Поиск «{q}»: нашёл «{}»{}. | search «{q}»: found «{}»{}. | music.rs:378 — лог<br>лог: lowercase, без ограничений<br>Строка пользователя распознана через каталог Deezer: что искали и что нашли; третий `{}` — casc.music.017 |
| casc.music.017 | , альбом «{}» | , album «{}» | music.rs:383 — лог<br>лог: lowercase, без ограничений<br>Дописывается к «Поиск «…»: нашёл …», если у трека известен альбом (в начале строки запятая и пробел) |
| casc.music.018 | Поиск «{q}»: в каталоге Deezer не нашёл — ищу звук прямо по этим словам. | search «{q}»: no match in the Deezer catalog — searching for the audio directly. | music.rs:390 — лог<br>лог: lowercase, без ограничений<br>Каталог Deezer ничего не вернул — каскад ищет звук по сырой строке |

#### Общие ошибки сети, файлов и списков

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.019 | непонятный ответ от {host} | unexpected response from {host} | music.rs:476 — причина отказа<br>причина отказа: первая строка<br>Ответ HTTP-запроса к API сервиса не разобрался как JSON; `{host}` — домен |
| casc.music.020 | файл не скачался | file download failed | music.rs:1678 — причина отказа<br>причина отказа: первая строка<br>`download_to`: скачанный файл меньше 1000 байт — эталон/файл не пригоден |
| casc.music.021 | список треков повреждён | tracklist is corrupted | music.rs:1353 — причина отказа<br>причина отказа: первая строка<br>JSON `vgdlist:`-файла, присланный расширением, не читается |

#### Spotify

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.022 | не понял ссылку Spotify | couldn't read Spotify link | music.rs:515 — причина отказа<br>причина отказа: первая строка<br>В ссылке нет `playlist/album/track/artist`-id (open.spotify.com или spotify.link) |
| casc.music.023 | Внимание: ключ Spotify не сработал: {e} | caution: Spotify key failed: {e} | music.rs:535 — лог<br>лог: lowercase, без ограничений<br>Web API с ключами пользователя упал — откат на встраиваемый плеер; `{e}` — причина |
| casc.music.024 | Ключ Spotify не сработал ({e}). {} | Spotify key failed ({e}). {} | music.rs:538 — примечание к списку<br>примечание: показывается в очереди/журнале<br>`note` списка при откате с ключа на плеер; второй `{}` = casc.music.025 или casc.music.026 |
| casc.music.025 | Без него видны только первые 100 треков. | without it only the first 100 tracks are visible. | music.rs:540 — примечание<br>примечание: коротко<br>Вариант хвоста casc.music.024, если список длиннее 100 треков |
| casc.music.026 | Список взят без ключа. | tracklist fetched without a key. | music.rs:542 — примечание<br>примечание: коротко<br>Вариант хвоста casc.music.024, если список короткий и урезания нет |
| casc.music.027 | Spotify отдал программе только первые 100 треков, а собрать весь список со страницы не вышло — скачаю первые 100. | Spotify only gave the app the first 100 tracks, and the full list couldn't be read from the page — downloading the first 100. | music.rs:579 — примечание (Android)<br>примечание: показывается в очереди<br>Android-подсказка `spotify_full_hint`, когда страница-агент не собрала весь плейлист |
| casc.music.028 | Spotify отдаёт программе только первые 100 треков. Чтобы скачать плейлист целиком, откройте его в браузере и нажмите кнопку расширения «скачать плейлист». | Spotify only gives the app the first 100 tracks. to download the whole playlist, open it in your browser and click the extension's «download playlist» button. | music.rs:581–582 — примечание (ПК)<br>примечание: показывается в очереди<br>ПК-подсказка `spotify_full_hint`: как получить плейлист целиком через расширение |
| casc.music.029 | Spotify: собираю весь плейлист со страницы open.spotify.com… | Spotify: collecting the full playlist from open.spotify.com… | music.rs:592 — лог<br>лог: lowercase, без ограничений<br>Запущена страница-агент (Android WebView), прокручивающая плейлист |
| casc.music.030 | Spotify: со страницы — {} трек(ов). | Spotify: from the page — {} track(s). | music.rs:596 — лог<br>лог: lowercase, без ограничений<br>Страница-агент отдала весь список: сколько треков собрано |
| casc.music.031 | Внимание: Spotify: на странице плейлиста нет треков. | caution: Spotify: no tracks on the playlist page. | music.rs:601 — лог<br>лог: lowercase, без ограничений<br>Агент ответил пустым списком — откат на встраиваемый плеер |
| casc.music.032 | Внимание: Spotify: страница плейлиста: {e} | caution: Spotify: playlist page: {e} | music.rs:602 — лог<br>лог: lowercase, без ограничений<br>Страница-агент упала с ошибкой; `{e}` — её текст |
| casc.music.033 | непонятный ответ страницы | unexpected page response | music.rs:616 — причина отказа<br>причина отказа: первая строка<br>JSON со страницы-агента не разобрался |
| casc.music.034 | Со страницы Spotify собрано {} из {total} треков. | found {} of {total} tracks on the Spotify page. | music.rs:640 — примечание к списку<br>примечание: показывается в очереди<br>Агент собрал список не целиком (в заголовке было больше треков) |
| casc.music.035 | Spotify не отдал страницу плеера (HTTP {}, {} байт{}) | Spotify didn't return the player page (HTTP {}, {} bytes{}) | music.rs:706 — причина отказа<br>причина отказа: первая строка<br>Встраиваемый плеер не отдал `__NEXT_DATA__`; третий `{}` — вставка «, «заголовок»» чужой страницы, отрисовавшейся вместо плеера (формат аналогичен casc.music.017) |
| casc.music.036 | {why}; ищу по названию трека. | {why}; searching by track title. | music.rs:724 — примечание к списку<br>примечание: показывается в очереди<br>Для одиночного трека плеер не отдался: берём название из oEmbed и идём в каскад; `{why}` = casc.music.035 |
| casc.music.037 | Spotify: нет данных | Spotify: no data | music.rs:735, music.rs:739 — причина отказа<br>причина отказа: первая строка<br>В HTML плеера не найден блок `__NEXT_DATA__` |
| casc.music.038 | Spotify: непонятные данные | Spotify: unexpected data | music.rs:741 — причина отказа<br>причина отказа: первая строка<br>JSON `__NEXT_DATA__` не разобрался |
| casc.music.039 | Spotify: плейлист не найден или закрыт | Spotify: playlist not found or private | music.rs:744 — причина отказа<br>причина отказа: первая строка<br>Поле `entity` в данных плеера пустое |
| casc.music.040 | непонятный ответ | unexpected response | music.rs:808 — причина отказа<br>причина отказа: первая строка<br>Ответ /api/token Spotify не разобрался как JSON |
| casc.music.041 | ключ не подошёл ({}) | key rejected ({}) | music.rs:811 — причина отказа<br>причина отказа: первая строка<br>Токен не получен; `{}` — `error_description` от Spotify |
| casc.music.042 | плейлисты и исполнители Spotify через ключ недоступны | Spotify playlists and artists aren't available with this key | music.rs:899 — причина отказа<br>причина отказа: первая строка<br>С февраля 2026 Web API не отдаёт чужие плейлисты и top-tracks: такой тип ссылки идёт через плеер/страницу |

#### Apple Music

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.043 | не понял ссылку Apple Music | couldn't read Apple Music link | music.rs:951, music.rs:958 — причина отказа<br>причина отказа: первая строка<br>В ссылке music.apple.com не найден тип (song/album/playlist/artist) |
| casc.music.044 | Apple Music: поддерживаются трек, альбом, плейлист и исполнитель | Apple Music: track, album, playlist and artist links are supported | music.rs:1024 — причина отказа<br>причина отказа: первая строка<br>Тип ссылки не из поддерживаемого набора |
| casc.music.045 | Apple Music не отдал страницу плейлиста | Apple Music didn't return the playlist page | music.rs:1033 — причина отказа<br>причина отказа: первая строка<br>В HTML плейлиста нет блока `serialized-server-data` |
| casc.music.046 | Apple Music: нет данных | Apple Music: no data | music.rs:1037, music.rs:1041 — причина отказа<br>причина отказа: первая строка<br>Обрезка блока данных страницы не удалась |
| casc.music.047 | Apple Music: непонятные данные | Apple Music: unexpected data | music.rs:1043 — причина отказа<br>причина отказа: первая строка<br>JSON страницы плейлиста не разобрался |
| casc.music.048 | Apple Music отдаёт программе только начало большого плейлиста. Чтобы скачать его целиком, откройте плейлист в браузере и нажмите кнопку расширения ↓. | Apple Music only gives the app the start of large playlists. to download the whole playlist, open it in your browser and click the extension's ↓ button. | music.rs:1094–1095 — примечание к списку<br>примечание: показывается в очереди<br>`note` при ≥100 треках: iTunes Lookup/страница отдаёт только начало; подсказка про расширение (со стрелкой «↓») |

#### Яндекс Музыка

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.049 | не понял ссылку Яндекс Музыки (нужен трек, альбом, артист или плейлист) | couldn't read Yandex Music link (expected a track, album, artist or playlist) | music.rs:1240 — причина отказа<br>причина отказа: первая строка<br>Путь ссылки music.yandex.* не совпал с поддерживаемыми шаблонами |
| casc.music.050 | Яндекс Музыка: плейлист не найден или закрыт | Yandex Music: playlist not found or private | music.rs:1246 — причина отказа<br>причина отказа: первая строка<br>API вернул пустой `result` для плейлиста |

#### Deezer и дискография

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.051 | не понял ссылку Deezer | couldn't read Deezer link | music.rs:1819, music.rs:1871 — причина отказа<br>причина отказа: первая строка<br>В ссылке deezer.com нет id альбома/плейлиста/трека/исполнителя |
| casc.music.052 | не понял, какой исполнитель | artist unclear, check your input | music.rs:1943 — причина отказа<br>причина отказа: первая строка<br>`deezer_discography` вызван с пустым именем |
| casc.music.053 | исполнитель не найден в каталоге | artist not found in the catalog | music.rs:1963, music.rs:1967 — причина отказа<br>причина отказа: первая строка<br>Поиск по каталогу Deezer не нашёл исполнителя |
| casc.music.054 | Дискография «{name}»: альбомов и синглов — {} | discography «{name}»: albums and singles — {} | music.rs:2065 — лог<br>лог: lowercase, без ограничений<br>Начало сбора дискографии: имя исполнителя и число релизов после дедупликации |

#### Tidal

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.055 | Tidal: не понял ссылку — нужна ссылка на трек или альбом | Tidal: couldn't read the link — use a track or album link | music.rs:2604 — причина отказа<br>причина отказа: первая строка<br>В пути ссылки нет сегмента track/album/playlist/mix/video |
| casc.music.056 | Tidal: в ссылке нет номера трека или альбома | Tidal: no track or album ID in the link | music.rs:2614 — причина отказа<br>причина отказа: первая строка<br>После типа записи в ссылке нет числового id |
| casc.music.057 | Tidal не отдал сведения о треке (удалён или недоступен в регионе) | Tidal didn't return track info (deleted or unavailable in your region) | music.rs:2618 — причина отказа<br>причина отказа: первая строка<br>На странице трека нет блока schema.org MusicRecording |
| casc.music.058 | Tidal не отдал название трека | Tidal didn't return the track title | music.rs:2632 — причина отказа<br>причина отказа: первая строка<br>Сведения получены, но поле `name` пустое |
| casc.music.059 | Tidal не отдал сведения об альбоме | Tidal didn't return album info | music.rs:2638 — причина отказа<br>причина отказа: первая строка<br>На странице альбома нет блока schema.org MusicAlbum |
| casc.music.060 | Tidal: альбом «{name}» ({artist}) — список треков беру из каталога Deezer. | Tidal: album «{name}» ({artist}) — getting the tracklist from the Deezer catalog. | music.rs:2641 — лог<br>лог: lowercase, без ограничений<br>Список треков Tidal без входа недоступен: название и исполнитель берутся со страницы, треки — из Deezer |
| casc.music.061 | альбома «{name}» нет в каталоге Deezer — вставьте названия треков, по одному на строку | album «{name}» isn't in the Deezer catalog — paste the track names, one per line | music.rs:2646 — причина отказа<br>причина отказа: первая строка<br>Каталог Deezer не нашёл этот альбом по исполнителю и названию; подсказка о ручном списке |
| casc.music.062 | Deezer не отдал треки альбома «{name}» | Deezer didn't return any tracks for «{name}» | music.rs:2650 — причина отказа<br>причина отказа: первая строка<br>Найденный альбом каталога оказался без треков |
| casc.music.063 | Tidal показывает треки плейлиста только после входа в аккаунт. Вставьте вместо ссылки названия треков («исполнитель — название», по одному на строку) — программа найдёт их сама. | Tidal only shows playlist tracks after sign-in. paste the track names instead («artist — title», one per line) — the app will find them. | music.rs:2657–2658 — причина отказа<br>причина отказа: первая строка<br>Ссылка на плейлист/микс Tidal: без входа список недоступен, предлагается текстовый список треков |

#### KHInsider и Internet Archive

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.064 | не понял ссылку KHInsider — нужна ссылка на альбом или трек (downloads.khinsider.com/game-soundtracks/album/…) | couldn't read KHInsider link — use an album or track link (downloads.khinsider.com/game-soundtracks/album/…) | music.rs:2670–2672 — причина отказа<br>причина отказа: первая строка<br>Ссылка не на страницу альбома/трека (например, форум KHInsider) |
| casc.music.065 | на странице альбома KHInsider нет треков | no tracks on the KHInsider album page | music.rs:2692 — причина отказа<br>причина отказа: первая строка<br>Таблица `songlist` пустая или отсутствует |
| casc.music.066 | не понял ссылку Internet Archive — нужна страница раздачи (archive.org/details/…) | couldn't read Internet Archive link — use the item page (archive.org/details/…) | music.rs:2750 — причина отказа<br>причина отказа: первая строка<br>Из ссылки archive.org не извлекается id раздачи |

#### Прочие сервисы: Amazon Music, Qobuz, Звук, Splice

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| casc.music.067 | {service}: по ссылке программа пока не может узнать название трека. Вставьте вместо ссылки «исполнитель — название» (можно несколько, по одной в строке) или передайте список через расширение браузера — программа найдёт трек сама. | {service}: the app can't read the track title from this link yet. paste «artist — title» instead (one per line, if you have multiple tracks) or send the list with the browser extension — the app will find the audio. | music.rs:2760–2761 — причина отказа<br>причина отказа: первая строка<br>Сервисы из OTHER_MUSIC (Amazon Music, Qobuz, Звук, Beatport, Shazam, Pandora, Napster, Anghami, Boomplay, МТС Музыка): метаданные по ссылке не собираются; `{service}` = casc.music.003/004 или латинское имя |
| casc.music.068 | Звук: не понял ссылку — нужна ссылка на трек, релиз или плейлист | Zvuk: couldn't read the link — use a track, release or playlist link | music.rs:2770 — причина отказа<br>причина отказа: первая строка<br>Ссылка zvuk.com не распознана парсером идентификаторов |
| casc.music.069 | Звук: каталог и звук отдаёт свой токен («Настройки → Аккаунты → Звук»). Пока его нет — вставьте вместо ссылки «исполнитель — название» (можно несколько, по одной в строке) или передайте список через расширение браузера. | Zvuk: your token enables catalog and audio access («settings → accounts → zvuk»). without it — paste «artist — title» instead (one per line, if you have multiple tracks) or send the list with the browser extension. | music.rs:2774–2775 — причина отказа<br>причина отказа: первая строка<br>У zvuk.com нет сохранённого токена: путь меню в настройках и два способа обойтись без него |
| casc.music.070 | сэмпл «{n}» | sample «{n}» | music.rs:2810 — подпись<br>подпись: часть описания Splice<br>Составная часть описания сэмпла Splice (название) |
| casc.music.071 | пак «{p}» | pack «{p}» | music.rs:2813 — подпись<br>подпись: часть описания Splice<br>Составная часть описания сэмпла Splice (пак) |
| casc.music.072 | тональность {k} | key {k} | music.rs:2827 — подпись<br>подпись: часть описания Splice<br>Составная часть описания сэмпла Splice (тональность из имени файла, например «Cmin») |
| casc.music.073 | это ссылка на Splice | this is a Splice link | music.rs:2830 — подпись<br>подпись: запасной вариант описания<br>Описание сэмпла, когда ни название, ни пак, ни темп/тональность вытащить не удалось |
| casc.music.074 | {what}. Сэмплы Splice продаются по подписке и скачиваются только в приложении Splice — откройте ссылку там. Искать копии платных сэмплов на других сайтах программа не будет. | {what}. Splice samples require a subscription and can only be downloaded in the Splice app — open the link there. the app won't look for copies of paid samples on other sites. | music.rs:2835–2836 — причина отказа<br>причина отказа: первая строка<br>Итоговое сообщение для ссылок Splice: `{what}` — описание из casc.music.070–073; объяснение, почему загрузка не выполняется |

## 7. Core sources, settings, queue and updates

### rust/core/src/accounts.rs (core.acc.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.acc.01 | неизвестный сервис «{key}» | unknown service «{key}» | accounts.rs:110, 168 — ошибка save_json/save_netscape<br>lowercase, без ограничений<br>возвращается расширению браузера и окну входа на телефоне, если ключ не youtube/soundcloud/bandcamp; {key} — пришедший ключ |
| core.acc.02 | нет кук | no cookies | accounts.rs:111 — ошибка save_json<br>lowercase, без ограничений<br>от расширения пришёл не массив кук (ok_or на cookies.as_array()) |
| core.acc.03 | # Very Good Downloader: вход в {} (из браузера) | # Very Good Downloader: signed in to {} (from browser) | accounts.rs:118 — заголовок файла кук<br>lowercase, без ограничений<br>2-я строка (комментарий) Netscape-файла accounts/<сервис>.txt, записываемого из кук расширения; {} — название сервиса (YouTube/SoundCloud/Bandcamp); виден, если пользователь откроет файл |
| core.acc.04 | куки не пришли | no cookies received | accounts.rs:156 — ошибка save_json<br>lowercase, без ограничений<br>после фильтра по доменам не записано ни одной куки — расширение прислало только чужие домены |
| core.acc.05 | # Very Good Downloader: вход в {} | # Very Good Downloader: signed in to {} | accounts.rs:171 — заголовок файла кук<br>lowercase, без ограничений<br>то же в save_netscape (готовый cookies.txt с телефона/окна входа) |
| core.acc.06 | нет кук {} | missing {} cookies | accounts.rs:185 — ошибка save_netscape<br>lowercase, без ограничений<br>в готовом Netscape-файле нет строк с доменами сервиса; {} — список доменов через запятую |
| core.acc.07 | не записать {}: {e} | couldn't write {}: {e} | accounts.rs:200 — ошибка write<br>lowercase, без ограничений<br>не удалось записать accounts/<сервис>.txt; {} — путь файла, {e} — ошибка ОС |
| core.acc.08 | VK | VK | accounts.rs:300 (SOURCES); 524 (ACCOUNTS) — название источника/сервиса<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>редактор порядка источников в настройках, поиск замены; на странице «Аккаунты» — что даёт вход |
| core.acc.09 | Яндекс Музыка | Yandex Music | accounts.rs:301 (SOURCES); 525 (ACCOUNTS) — название источника/сервиса<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>то же: список источников и страница «Аккаунты» |
| core.acc.10 | YouTube Music | YouTube Music | accounts.rs:302 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>редактор порядка источников в настройках, поиск замены |
| core.acc.11 | SoundCloud | SoundCloud | accounts.rs:303 (SOURCES); 527 (ACCOUNTS) — название источника/сервиса<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>редактор порядка источников и страница «Аккаунты» |
| core.acc.12 | Audius | Audius | accounts.rs:304 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>редактор порядка источников в настройках |
| core.acc.13 | YouTube | YouTube | accounts.rs:305 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>редактор порядка источников в настройках |
| core.acc.14 | Soulseek | Soulseek | accounts.rs:306 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>P2P-источник; редактор порядка источников |
| core.acc.15 | Трекеры | Trackers | accounts.rs:307 (SOURCES) — название источника<br>lowercase, ≤1–2 слова<br>P2P-источник (BitTorrent/Torznab); редактор порядка источников |
| core.acc.16 | Deezer | Deezer | accounts.rs:308 (SOURCES); 530 (ACCOUNTS) — название источника/сервиса<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>редактор порядка источников и страница «Аккаунты» |
| core.acc.17 | Hi-Res (Tidal/Qobuz) | Hi-Res (Tidal/Qobuz) | accounts.rs:309 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (аббревиатуры — как есть)<br>шлюз lossless Tidal/Qobuz; редактор порядка источников |
| core.acc.18 | KHInsider | KHInsider | accounts.rs:310 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>ost'ы игр (игровые саундтреки); редактор порядка источников |
| core.acc.19 | Internet Archive | Internet Archive | accounts.rs:311 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>FLAC-раздачи archive.org; редактор порядка источников |
| core.acc.20 | NetEase | NetEase | accounts.rs:312 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>NetEase Cloud Music через пул шлюзов; редактор порядка источников |
| core.acc.21 | Звук | Zvuk | accounts.rs:313 (SOURCES); 533 (ACCOUNTS) — название источника/сервиса<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>прямой FLAC по токену zvuk_token; редактор порядка источников и страница «Аккаунты» |
| core.acc.22 | Bandcamp | Bandcamp | accounts.rs:314 (SOURCES); 528 (ACCOUNTS) — название источника/сервиса<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>$0 и купленные релизы; редактор порядка источников и страница «Аккаунты» |
| core.acc.23 | Hitmoz (MP3) | Hitmoz (MP3) | accounts.rs:315 (SOURCES) — название источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>каталог прямых MP3 (lossy-only); редактор порядка источников |
| core.acc.24 | YouTube и YouTube Music | YouTube and YouTube Music | accounts.rs:526 — название сервиса на странице «Аккаунты»<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>страница «Аккаунты» (ПК и телефон): сервис входа по кукам браузера |
| core.acc.25 | Spotify | Spotify | accounts.rs:529 — название сервиса на странице «Аккаунты»<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>страница «Аккаунты»: вход даёт только списки треков (звук защищён DRM) |
| core.acc.26 | Tidal | Tidal | accounts.rs:531 — название сервиса на странице «Аккаунты»<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>страница «Аккаунты»: только плейлисты/избранное через расширение |
| core.acc.27 | Qobuz | Qobuz | accounts.rs:532 — название сервиса на странице «Аккаунты»<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>страница «Аккаунты»: только плейлисты/избранное через расширение |
| core.acc.28 | Splice | Splice | accounts.rs:534 — название сервиса на странице «Аккаунты»<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>страница «Аккаунты»: метаданные сэмплов, сами сэмплы только в приложении Splice |
| core.acc.29 | вк | vk | accounts.rs:368 (BASE_SOURCES) — подпись базового источника<br>lowercase, ≤1–2 слова<br>плашка готовности под пресетами и шпаргалка на главном экране |
| core.acc.30 | яндекс музыка | yandex music | accounts.rs:369 (BASE_SOURCES) — подпись базового источника<br>lowercase, ≤1–2 слова<br>плашка готовности под пресетами и шпаргалка на главном экране |
| core.acc.31 | soulseek | soulseek | accounts.rs:370 (BASE_SOURCES) — подпись базового источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>плашка готовности под пресетами и шпаргалка на главном экране |
| core.acc.32 | khinsider | khinsider | accounts.rs:371 (BASE_SOURCES) — подпись базового источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>плашка готовности под пресетами и шпаргалка на главном экране |
| core.acc.33 | bandcamp | bandcamp | accounts.rs:372 (BASE_SOURCES) — подпись базового источника<br>lowercase, ≤1–2 слова (имена собственные — как есть)<br>плашка готовности под пресетами и шпаргалка на главном экране |
| core.acc.34 | звук прямо из vk (часто mp3 320 и редкие треки), поиск замены там первым | audio directly from vk (often mp3 320 and rare tracks), search there first for replacements | accounts.rs:524 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты» (ПК и телефон), строка для VK |
| core.acc.35 | с подпиской плюс — flac (бывает hi-res 24 бит), иначе mp3 320 / aac; поиск замены там | with plus — flac (sometimes 24-bit hi-res), otherwise mp3 320 / aac; search there for replacements | accounts.rs:525 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для Яндекс Музыки |
| core.acc.36 | с premium — aac 256 kbps вместо opus ~160; 18+ и закрытые видео | with premium — aac 256 kbps instead of opus ~160; 18+ and private videos | accounts.rs:526 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для YouTube/YouTube Music |
| core.acc.37 | с go+ — aac 256 kbps и треки go+, которые без входа отдаются отрывком | with go+ — aac 256 kbps and full go+ tracks, which are limited to previews without an account | accounts.rs:527 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для SoundCloud |
| core.acc.38 | прямой flac бесплатных ($0) и купленных релизов; у остальных — поиск замены в обычных источниках | direct flac for free ($0) and purchased releases; for anything else — search the usual sources for replacements | accounts.rs:528 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для Bandcamp |
| core.acc.39 | свои плейлисты, «любимые треки» и списки больше 100 треков — кнопкой расширения на странице | your playlists, «liked songs» and lists over 100 tracks — use the extension button on the page | accounts.rs:529 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для Spotify (звук не качается — DRM) |
| core.acc.40 | свои плейлисты и «любимые треки» — кнопкой расширения на странице | your playlists and «liked songs» — use the extension button on the page | accounts.rs:530 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для Deezer (звук не качается — DRM) |
| core.acc.41 | свои плейлисты и избранное — кнопкой расширения на listen.tidal.com | your playlists and favorites — use the extension button on listen.tidal.com | accounts.rs:531 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для Tidal (звук не качается — DRM) |
| core.acc.42 | плейлисты и избранное — кнопкой расширения на play.qobuz.com | playlists and favorites — use the extension button on play.qobuz.com | accounts.rs:532 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для Qobuz (звук не качается — DRM) |
| core.acc.43 | плейлисты и «моя музыка» — кнопкой расширения на zvuk.com | playlists and «my music» — use the extension button on zvuk.com | accounts.rs:533 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для Звука (звук не качается — DRM) |
| core.acc.44 | название, bpm и тональность сэмпла по ссылке; сами сэмплы — только в приложении splice | sample name, bpm and key from the link; audio — only available in the splice app | accounts.rs:534 — описание «что даёт вход» (ACCOUNTS.gives)<br>lowercase, без ограничений<br>страница «Аккаунты», строка для Splice |

### rust/core/src/settings.rs (core.settings.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.settings.01 | Нет | none | settings.rs:12 (EDIT_FORMATS); 25 (edit_name, fallback) — подпись значения настройки<br>короткая подпись (1–2 слова)<br>выпадающий список «формат эдита» (настройка edit): значение "none" — копия для монтажа не сохраняется |
| core.settings.02 | H.264 MP4 + AAC | H.264 MP4 + AAC | settings.rs:13 (EDIT_FORMATS) — подпись значения настройки<br>короткая подпись (имена форматов — как есть)<br>значение edit="h264": копия для монтажа в H.264 MP4 |
| core.settings.03 | ProRes 422 HQ MOV + PCM | ProRes 422 HQ MOV + PCM | settings.rs:14 (EDIT_FORMATS) — подпись значения настройки<br>короткая подпись (имена форматов — как есть)<br>значение edit="prores": копия для монтажа в ProRes |

### rust/core/src/queue.rs (core.queue.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.queue.01 | ставлю на паузу… | pausing… | queue.rs:321 — сообщение карточки (Job.message)<br>lowercase, статус в карточке<br>при паузе идущей загрузки: карточка показывает это сообщение, пока нить не отменит процесс с пометкой «ради паузы» |
| core.queue.02 | уже скачано раньше | already downloaded | queue.rs:508 — сообщение карточки по завершении (Job.message)<br>lowercase, статус в карточке<br>Finish(Done) с пустым списком файлов — всё было в архиве скачанного |
| core.queue.03 | файлов: {} | files: {} | queue.rs:510 (format! по files.len()); 560 (format! по files) — сообщение карточки и заявки<br>lowercase, статус в карточке<br>Finish(Done): сколько файлов скачано; то же в TicketState::Done для заявки из браузера/телефона (GET /status) |
| core.queue.04 | отменено | canceled | queue.rs:557 — TicketState::Error<br>lowercase, статус-бейдж<br>заявка из браузера/уведомления на телефоне: все карточки группы отменены; та же строка в update.rs:528, 539 (см. core.update.13) |
| core.queue.05 | уже было скачано раньше | already downloaded | queue.rs:559 — TicketState::Done<br>lowercase, статус в карточке<br>заявка из браузера/телефона: файлы скачаны раньше, новых нет |
| core.queue.06 | Ошибка ({url}): {m} | error ({url}): {m} | queue.rs:614 — строка журнала (Event::Log)<br>lowercase, без ограничений<br>журнал задач: задача упала с ошибкой; {url} — ссылка, {m} — текст ошибки из загрузчика |

### rust/core/src/catalog.rs (core.catalog.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.catalog.01 | поиск сломался | search failed | catalog.rs:77, 78, 79 — ошибка Catalog::search<br>lowercase, без ограничений<br>окно поиска по названию (Deezer): упала нить поиска исполнителей/альбомов/треков; обычно нет сети |
| core.catalog.02 | исполнитель · {} | artist · {} | catalog.rs:96 — вторая строка результата (Hit.sub)<br>lowercase, подпись<br>подзаголовок карточки исполнителя в результатах поиска; {} — plural(«релиз», «релиза», «релизов») из core.catalog.03 |
| core.catalog.03 | релиз | release | catalog.rs:96 — форма plural(1)<br>lowercase, 1 слово<br>«исполнитель · 12 релизов» — форма «один» (also 2–4 «релиза», 5+ «релизов») |
| core.catalog.04 | релиза | releases | catalog.rs:96 — форма plural(2–4)<br>lowercase, 1 слово<br>см. core.catalog.03 |
| core.catalog.05 | релизов | releases | catalog.rs:96 — форма plural(5+)<br>lowercase, 1 слово<br>см. core.catalog.03 |
| core.catalog.06 | исполнитель | artist | catalog.rs:98 — вторая строка результата (Hit.sub)<br>lowercase, 1 слово<br>подзаголовок карточки исполнителя, если у Deezer нет числа альбомов (nb_album = 0) |
| core.catalog.07 | сингл | single | catalog.rs:113 — тип релиза (record_type "single")<br>lowercase, 1 слово<br>подзаголовок альбома в поиске и окне дискографии: «Daft Punk · сингл · 1 трек» |
| core.catalog.08 | сборник | compilation | catalog.rs:115 — тип релиза (record_type "compile")<br>lowercase, 1 слово<br>подзаголовок альбома; вариант "ep" → «EP» (латиница) |
| core.catalog.09 | альбом | album | catalog.rs:116 — тип релиза (default)<br>lowercase, 1 слово<br>подзаголовок альбома в поиске и окне дискографии |
| core.catalog.10 | трек | track | catalog.rs:120 — форма plural(1)<br>lowercase, 1 слово<br>«N треков» в подзаголовке альбома (also «трека» 2–4, «треков» 5+) |
| core.catalog.11 | трека | tracks | catalog.rs:120 — форма plural(2–4)<br>lowercase, 1 слово<br>см. core.catalog.10 |
| core.catalog.12 | треков | tracks | catalog.rs:120 — форма plural(5+)<br>lowercase, 1 слово<br>см. core.catalog.10 |
| core.catalog.13 | исполнитель не найден в каталоге | artist not found in the catalog | catalog.rs:260 — ошибка artist()<br>lowercase, без ограничений<br>окно дискографии: Deezer ответил error на GET /artist/{id} |

### rust/core/src/sort.rs (core.sort.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.sort.01 | Разное | Other | sort.rs:14 (FALLBACK_TOPIC) — имя темы/папки<br>имя папки, 1 слово<br>папка, когда тема не определилась ни по словам, ни по категории YouTube; пишется в topics.json |
| core.sort.02 | Эдиты | Edits | sort.rs:22 (default_topics) — имя темы/папки<br>имя папки, 1 слово<br>тема по ключевым словам (edit/amv/монтаж…) и категории; также CATEGORY_TOPICS-подобное имя в редакторе категорий |
| core.sort.03 | эдит | edit | sort.rs:26 — ключевое слово темы «Эдиты» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json; правится в редакторе категорий; то же слово в NICK_NOISE (sort.rs:174 — внутренний список, не показывается) |
| core.sort.04 | эдиты | edits | sort.rs:27 — ключевое слово темы «Эдиты» (topics.json)<br>lowercase, 1 слово<br>то же; повтор в NICK_NOISE (sort.rs:173 — не показывается) |
| core.sort.05 | монтаж | montage | sort.rs:31 — ключевое слово темы «Эдиты» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.06 | Туториалы | Tutorials | sort.rs:43 (default_topics); 134, 135 (CATEGORY_TOPICS: "Education", "Howto & Style") — имя темы/папки<br>имя папки, 1 слово<br>тема/папка категорий; YouTube-категории Education и Howto & Style → «Туториалы» |
| core.sort.07 | туториал | tutorial | sort.rs:46 — ключевое слово темы «Туториалы» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.08 | урок | lesson | sort.rs:47 — ключевое слово темы «Туториалы» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.09 | как сделать | how to | sort.rs:49 — ключевое слово темы «Туториалы» (topics.json)<br>lowercase, 2 слова<br>слово в списке темы в topics.json |
| core.sort.10 | гайд | guide | sort.rs:51 — ключевое слово темы «Туториалы» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.11 | курс | course | sort.rs:52 — ключевое слово темы «Туториалы» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.12 | разбор | breakdown | sort.rs:54 — ключевое слово темы «Туториалы» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.13 | Моушн и VFX | Motion and VFX | sort.rs:58 (default_topics) — имя темы/папки<br>имя папки, ≤3 слова (VFX — как есть)<br>тема/папка категорий |
| core.sort.14 | моушн | motion | sort.rs:61 — ключевое слово темы «Моушн и VFX» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.15 | Игры | Gaming | sort.rs:75 (default_topics); 131 (CATEGORY_TOPICS: "Gaming") — имя темы/папки<br>имя папки, 1 слово<br>тема/папка категорий; YouTube-категория Gaming → «Игры» |
| core.sort.16 | геймплей | gameplay | sort.rs:78 — ключевое слово темы «Игры» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.17 | прохождение | walkthrough | sort.rs:79 — ключевое слово темы «Игры» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.18 | Музыка | Music | sort.rs:96 (default_topics); 132 (CATEGORY_TOPICS: "Music") — имя темы/папки<br>имя папки, 1 слово<br>тема/папка категорий; YouTube-категория Music → «Музыка» |
| core.sort.19 | клип | music video | sort.rs:101 — ключевое слово темы «Музыка» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.20 | альбом | album | sort.rs:106 — ключевое слово темы «Музыка» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.21 | концерт | concert | sort.rs:107 — ключевое слово темы «Музыка» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.22 | Кино | Film | sort.rs:112 (default_topics); 133 (CATEGORY_TOPICS: "Film & Animation") — имя темы/папки<br>имя папки, 1 слово<br>тема/папка категорий; YouTube-категория Film & Animation → «Кино» |
| core.sort.23 | трейлер | trailer | sort.rs:115 — ключевое слово темы «Кино» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.24 | фильм | movie | sort.rs:117 — ключевое слово темы «Кино» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.25 | сцена | scene | sort.rs:120 — ключевое слово темы «Кино» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.26 | сериал | series | sort.rs:121 — ключевое слово темы «Кино» (topics.json)<br>lowercase, 1 слово<br>слово в списке темы в topics.json |
| core.sort.27 | Технологии | Tech | sort.rs:136 (CATEGORY_TOPICS: "Science & Technology") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.28 | Авто | Cars | sort.rs:137 (CATEGORY_TOPICS: "Autos & Vehicles") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.29 | Спорт | Sports | sort.rs:138 (CATEGORY_TOPICS: "Sports") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.30 | Юмор | Comedy | sort.rs:139 (CATEGORY_TOPICS: "Comedy") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.31 | Развлечения | Entertainment | sort.rs:140 (CATEGORY_TOPICS: "Entertainment") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.32 | Блоги | Vlogs | sort.rs:141 (CATEGORY_TOPICS: "People & Blogs") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.33 | Новости | News | sort.rs:142 (CATEGORY_TOPICS: "News & Politics") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.34 | Путешествия | Travel | sort.rs:143 (CATEGORY_TOPICS: "Travel & Events") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.35 | Животные | Animals | sort.rs:144 (CATEGORY_TOPICS: "Pets & Animals") — имя темы/папки<br>имя папки, 1 слово<br>маппинг YouTube-категории на русское имя темы |
| core.sort.36 | не удалось сохранить категории: {e} | couldn't save categories: {e} | sort.rs:198 — ошибка save_topics<br>lowercase, без ограничений<br>окно программы: не записался topics.json (правка категорий); {e} — ошибка ОС |
| core.sort.37 | Одноклассники | Odnoklassniki | sort.rs:357 (KNOWN: "ok.ru") — название сайта<br>имя сайта, 1 слово<br>тема для видео не с YouTube: detect_topic берёт site_name вместо «Разное» (Pinterest, TikTok, VK…) |
| core.sort.38 | Дзен | Dzen | sort.rs:361 (KNOWN: "dzen") — название сайта<br>имя сайта, 1 слово<br>то же: имя сайта как тема для видео не с YouTube |
| core.sort.39 | Без названия | Untitled | sort.rs:397 — имя папки (safe_name, fallback)<br>короткая подпись, 2 слова<br>папка/файл, когда после очистки имени не осталось символов |
| core.sort.40 | Неизвестный канал | Unknown channel | sort.rs:525 — имя папки канала<br>короткая подпись, 2 слова<br>папка канала в «Категория/Канал», когда у видео нет channel/uploader |
| core.sort.41 | Перемещено файлов: {moved} | files moved: {moved} | sort.rs:697 — строка журнала (apply_plan)<br>lowercase, без ограничений<br>журнал задач после «Разложить по папкам»: сколько файлов перемещено |

### rust/core/src/update.rs (core.update.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.update.01 | непонятный ответ от {} (код {}) | unexpected response from {} (code {}) | update.rs:381 — ошибка check<br>lowercase, без ограничений<br>проверка обновлений: GitHub вернул не JSON; {} — хост, {код} — HTTP-статус |
| core.update.02 | нет списка релизов | no release list | update.rs:387 — дефолтный текст в github ответил {}<br>lowercase, без ограничений<br>подставляется, если GitHub не прислал поле message при не-200 |
| core.update.03 | github ответил {}: {msg} | GitHub returned {}: {msg} | update.rs:388 — ошибка check<br>lowercase, без ограничений<br>проверка обновлений: не-200 или не массив; {} — статус, {msg} — текст GitHub |
| core.update.04 | у версии {} нет контрольной суммы SHA-256 — обновление не ставится | version {} has no SHA-256 checksum — update won't install | update.rs:405 — ошибка check<br>lowercase, без ограничений<br>найденный релиз без digest и без .sha256 — обновление не предлагается; {} — версия |
| core.update.05 | непонятная версия «{current}» | unrecognized version «{current}» | update.rs:414 — ошибка check_str<br>lowercase, без ограничений<br>check_str из Kotlin: строка версии не разбирается как semver |
| core.update.06 | нет контрольной суммы SHA-256 | no SHA-256 checksum | update.rs:437 — ошибка verify<br>lowercase, без ограничений<br>verify вызван с пустым/неверным хэшем |
| core.update.07 | размер не совпал: {len} байт вместо {size} | size mismatch: got {len} bytes instead of {size} | update.rs:440 — ошибка verify<br>lowercase, без ограничений<br>проверка скачанного файла: размер не совпал |
| core.update.08 | контрольная сумма не совпала — файл повреждён или подменён | checksum mismatch — file is corrupted or was tampered with | update.rs:444 — ошибка verify<br>lowercase, без ограничений<br>SHA-256 скачанного файла не совпал с ожидаемым |
| core.update.09 | нет контрольной суммы SHA-256 — обновление не ставится | no SHA-256 checksum — update won't install | update.rs:504 — ошибка download_impl<br>lowercase, без ограничений<br>скачивание: в Release пустой sha256; без контрольной суммы качать нельзя |
| core.update.10 | странное имя файла обновления «{name}» | unexpected update filename «{name}» | update.rs:507 — ошибка download_impl<br>lowercase, без ограничений<br>имя ассета пустое или содержит путь/точку в начале — защита от записи мимо папки |
| core.update.11 | ссылка на обновление не https | update link isn't https | update.rs:512 — ошибка download_impl<br>lowercase, без ограничений<br>ассет не по https (http разрешён только с VGD_UPDATE_URL для отладки) |
| core.update.12 | папка {}: {e} | folder {}: {e} | update.rs:514 — ошибка download_impl<br>lowercase, без ограничений<br>не создать папку для скачанных обновлений; {} — путь, {e} — ошибка ОС |
| core.update.13 | отменено | canceled | update.rs:528, 539 — ошибка download_impl<br>lowercase, статус-бейдж<br>пользователь отменил скачивание (on_progress вернул false); повтор в queue.rs:557 (core.queue.04) |
| core.update.14 | не удалось сохранить {}: {e} | couldn't save {}: {e} | update.rs:550 — ошибка download_impl<br>lowercase, без ограничений<br>.part проверен, но переименовать в итоговый файл не удалось; {} — путь |
| core.update.15 | сеть: {e} | network: {e} | update.rs:577 — ошибка fetch (Fail::Retry)<br>lowercase, без ограничений<br>сетевой сбой запроса ассета; префикс «сеть:» — маркер сетевой ошибки |
| core.update.16 | сервер не принял докачку — начинаю заново | server refused to resume — restarting the download | update.rs:586 — ошибка fetch (Fail::Retry, HTTP 416)<br>lowercase, без ограничений<br>.part испорчен или уже полный — докачка отменяется, файл начинается заново |
| core.update.17 | сервер ответил {code} | server returned {code} | update.rs:589 — ошибка fetch (Fail::Retry, 408/425/429/5xx)<br>lowercase, без ограничений<br>временный ответ сервера — докачка повторится |
| core.update.18 | сервер ответил {code} на {} | server returned {code} for {} | update.rs:592 — ошибка fetch (Fail::Fatal)<br>lowercase, без ограничений<br>постоянный ответ сервера — попытки бессмысленны; {} — хост |
| core.update.19 | {}: {e} | {}: {e} | update.rs:603 — ошибка fetch (Fail::Fatal, открытие .part)<br>lowercase, без ограничений<br>не открыть/создать файл .part; {} — путь, {e} — ошибка ОС |
| core.update.20 | запись {}: {e} | writing {}: {e} | update.rs:628 — ошибка fetch (Fail::Fatal, write_all)<br>lowercase, без ограничений<br>ошибка записи в .part; {} — путь, {e} — ошибка ОС |
| core.update.21 | сеть: обрыв на {} из {} МБ ({e}) | network: connection lost at {} of {} MB ({e}) | update.rs:621 — ошибка fetch (Fail::Retry, ошибка чтения)<br>lowercase, без ограничений<br>обрыв во время скачивания; {} — скачано/всего МБ, {e} — ошибка |
| core.update.22 | сеть: соединение закрылось на {} из {} МБ | network: connection closed at {} of {} MB | update.rs:638 — ошибка fetch (Fail::Retry, мало байт)<br>lowercase, без ограничений<br>соединение закрылось раньше конца файла; {} — скачано/всего МБ |

## 8. Core account pools, fingerprinting, media, themes and networking

### rust/core/src/pool_breaker.rs (ID: core.pool.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.pool.01 | не нашл | no match | pool_breaker.rs:145, 206, 252 — маркер классификации<br>подстрока-маркер (не UI)<br>«не нашлось/не нашёлся» в тексте ошибки = штатный промах поиска; breaker не открывается (is_track_miss, is_netease_death, is_pool_death) |
| core.pool.02 | не найден | not found | pool_breaker.rs:145, 206, 253 — маркер классификации<br>подстрока-маркер (не UI)<br>«трек … не найден» — штатный промах, счётчик провалов не растёт |
| core.pool.03 | пустой поиск | empty search | pool_breaker.rs:145, 254 — маркер классификации<br>подстрока-маркер (не UI)<br>пустой результат поиска — не смерть пула |
| core.pool.04 | не нашёлся | lossless not found | pool_breaker.rs:206 — маркер классификации<br>подстрока-маркер (не UI)<br>«lossless не нашёлся» на NetEase — штатный ответ, не смерть GD-шлюза (is_netease_death) |
| core.pool.05 | нет прямого скачивания | no direct download | pool_breaker.rs:255 — маркер классификации<br>подстрока-маркер (не UI)<br>отказ «нет прямого скачивания» — штатный, breaker не открывает |
| core.pool.06 | недоступен (нет подписки | unavailable (no subscription | pool_breaker.rs:256 — маркер классификации<br>подстрока-маркер (не UI)<br>FLAC недоступен без подписки (Звук) — штатный отказ, не провал пула |
| core.pool.07 | токен | token | pool_breaker.rs:262 — маркер классификации<br>подстрока-маркер (не UI)<br>«рабочих ARL-токенов нет» — пул умер, провал считается (is_pool_death) |
| core.pool.08 | кулаун | cooldown | pool_breaker.rs:263 — маркер классификации<br>подстрока-маркер (не UI)<br>«все шлюзы на кулдауне» — пул умер целиком |
| core.pool.09 | шлюз | gateway | pool_breaker.rs:264 — маркер классификации<br>подстрока-маркер (не UI)<br>любой отказ со словом «шлюз» — признак смерти пула |
| core.pool.10 | не сработал | didn't work | pool_breaker.rs:265 — маркер классификации<br>подстрока-маркер (не UI)<br>«ни один ARL не сработал» — провал пула |
| core.pool.11 | не отвечает | not responding | pool_breaker.rs:266 — маркер классификации<br>подстрока-маркер (не UI)<br>шлюз/пул не отвечает — провал пула |
| core.pool.12 | сеть | network | pool_breaker.rs:267 — маркер классификации<br>подстрока-маркер (не UI)<br>«сеть: …» — сетевой провал (дополнительно проверяется net::is_network_error) |
| core.pool.13 | не задан | not configured | pool_breaker.rs:268 — маркер классификации<br>подстрока-маркер (не UI)<br>«шлюзы lossless не заданы» — пул не сконфигурирован, считается смертью |
| core.pool.14 | ни один | none of | pool_breaker.rs:270 — маркер классификации<br>подстрока-маркер (не UI)<br>«ни один …» (ARL/шлюз) — пул умер целиком |

### rust/core/src/media.rs (ID: core.media.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.media.01 | Б | B | media.rs:152 — подпись (единица размера)<br>lowercase, коротко<br>fmt_bytes: «1.0 Б» — размер файла в журнале задачи и интерфейсе |
| core.media.02 | КБ | KB | media.rs:152 — подпись (единица размера)<br>lowercase, коротко<br>fmt_bytes: размер в килобайтах |
| core.media.03 | МБ | MB | media.rs:152 — подпись (единица размера)<br>lowercase, коротко<br>fmt_bytes: размер в мегабайтах |
| core.media.04 | ГБ | GB | media.rs:152 — подпись (единица размера)<br>lowercase, коротко<br>fmt_bytes: размер в гигабайтах |
| core.media.05 | ТБ | TB | media.rs:158 — подпись (единица размера)<br>lowercase, коротко<br>fmt_bytes: размер в терабайтах (когда больше 1024 ГБ) |
| core.media.06 | padded 24-bit (реально 16 бит) | padded 24-bit (actually 16-bit) | media.rs:289 — журнал турнира Hi-Res<br>lowercase, без ограничений<br>hires_quality_text: заявленный 24-bit оказался пустым padding'ом (младшие 8/16 бит нулевые) — описание качества кандидата |
| core.media.07 | апсэмпл {}-bit | upsampled {}-bit | media.rs:291 — журнал турнира Hi-Res<br>lowercase, без ограничений<br>hires_quality_text: частота выше 88,2 кГц, но энергии выше 23 кГц нет — апсэмпл; {} — разрядность |
| core.media.08 | честный {}-bit | genuine {}-bit | media.rs:293 — журнал турнира Hi-Res<br>lowercase, без ограничений<br>hires_quality_text: разрядность без padding'а; {} — разрядность |
| core.media.09 | {bits} / {khz} кГц | {bits} / {khz} kHz | media.rs:295 — журнал турнира Hi-Res<br>lowercase, без ограничений<br>вторая часть строки качества: разрядность и частота («честный 24-bit / 96 кГц») |
| core.media.10 | не удалось прочитать сведения о файле (ffmpeg: {}, существует: {}) | couldn't read file info (ffmpeg: {}, exists: {}) | media.rs:381 — ошибка антифейк-проверки<br>lowercase, без ограничений<br>is_authentic_lossless: ffmpeg не найден или файл не читается — спектральную проверку отменяют, файл не выбрасывают; {} — путь и есть ли ffmpeg |
| core.media.11 | ffmpeg не прочитал звук файла | ffmpeg couldn't decode the file's audio | media.rs:404 — ошибка антифейк-проверки<br>lowercase, без ограничений<br>is_authentic_lossless: ни одно окно звука не декодировалось — вердикта нет |

### rust/core/src/theme.rs (ID: core.theme.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.theme.01 | цвет «{s}» — нужно #rrggbb | color «{s}» — expected #rrggbb | theme.rs:52 — ошибка разбора темы<br>lowercase, без ограничений<br>serde-ошибка чтения файла темы: значение цвета не «#rrggbb»; попадает в список ошибок тем в редакторе |
| core.theme.02 | моноширинный | monospace | theme.rs:58 — подпись шрифта в редакторе<br>lowercase, коротко<br>FONTS: человеческое имя шрифта «mono» в редакторе тем |
| core.theme.03 | тонкие | thin | theme.rs:63 — подпись набора значков<br>lowercase, коротко<br>ICON_SETS: имя набора «line» (Segoe MDL2) |
| core.theme.04 | символы | symbols | theme.rs:63 — подпись набора значков<br>lowercase, коротко<br>ICON_SETS: имя набора «symbols» (обычные символы ↓ ⚙ ☰) |
| core.theme.05 | фон | background | theme.rs:235 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись поля bg — фон окна |
| core.theme.06 | боковая панель | sidebar | theme.rs:236 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись sidebar |
| core.theme.07 | край боковой панели | sidebar edge | theme.rs:237 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись sidebar_line |
| core.theme.08 | карточки и кнопки | cards and buttons | theme.rs:238 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись surface |
| core.theme.09 | наведение | hover | theme.rs:239 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись surface_hi |
| core.theme.10 | маленькие кнопки | pills | theme.rs:240 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись pill |
| core.theme.11 | рамки | borders | theme.rs:241 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись border |
| core.theme.12 | разделители в карточках | card dividers | theme.rs:242 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись divider |
| core.theme.13 | рамка пустой очереди | empty queue border | theme.rs:243 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись outline |
| core.theme.14 | всплывающие окна | pop-ups | theme.rs:244 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись window |
| core.theme.15 | поля ввода | input fields | theme.rs:245 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись field |
| core.theme.16 | выделение текста | selection | theme.rs:246 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись selection |
| core.theme.17 | текст | text | theme.rs:247 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись text |
| core.theme.18 | текст при наведении | hover text | theme.rs:248 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись text_hover |
| core.theme.19 | приглушённый текст | muted text | theme.rs:249 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись muted |
| core.theme.20 | бледный текст | faint text | theme.rs:250 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись faint |
| core.theme.21 | акцент (главная кнопка) | accent (primary button) | theme.rs:251 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись accent |
| core.theme.22 | акцент при наведении | accent hover | theme.rs:252 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись accent_hover |
| core.theme.23 | текст на акценте | text on accent | theme.rs:253 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись on_accent |
| core.theme.24 | тумблер выключен | switch off | theme.rs:254 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись toggle_off |
| core.theme.25 | кружок тумблера выкл. | off thumb. | theme.rs:255 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись knob_off |
| core.theme.26 | кружок тумблера вкл. | on thumb. | theme.rs:256 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись knob_on |
| core.theme.27 | полоса прогресса | progress bar | theme.rs:257 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись track |
| core.theme.28 | готово | done | theme.rs:258 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись ok (зелёные плашки успеха) |
| core.theme.29 | фон зелёных плашек | success background | theme.rs:259 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись ok_bg |
| core.theme.30 | ошибка | error | theme.rs:260 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись err |
| core.theme.31 | внимание | caution | theme.rs:261 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись warn (жёлтые плашки) |
| core.theme.32 | фон жёлтых плашек | caution background | theme.rs:262 — подпись цвета в редакторе тем<br>lowercase, коротко<br>colors_mut: подпись warn_bg |
| core.theme.33 | без названия | untitled | theme.rs:284 — запасное имя темы<br>lowercase, коротко<br>Theme::sanitize: файл темы без поля name → тема называется «без названия» |
| core.theme.34 | тёмная | dark | theme.rs:293 — имя встроенной темы<br>lowercase, коротко<br>dark(): название темы по умолчанию в списке тем |
| core.theme.35 | светлая | light | theme.rs:333 — имя встроенной темы<br>lowercase, коротко<br>light(): название светлой темы |
| core.theme.36 | закат | sunset | theme.rs:373 — имя встроенной темы<br>lowercase, коротко<br>sunset(): название тёмно-фиолетовой темы с оранжевым акцентом |
| core.theme.37 | терминал | terminal | theme.rs:413 — имя встроенной темы<br>lowercase, коротко<br>terminal(): название зелёной «терминальной» темы |
| core.theme.38 | неон | neon | theme.rs:453 — имя встроенной темы<br>lowercase, коротко<br>neon(): название темы со свечением и градиентом |
| core.theme.39 | облако | cloud | theme.rs:504 — имя встроенной темы<br>lowercase, коротко<br>cloud(): название светлой мягкой темы с нижней навигацией |
| core.theme.40 | бумага | paper | theme.rs:554 — имя встроенной темы<br>lowercase, коротко<br>paper(): название «газетной» темы с квадратными углами |
| core.theme.41 | material 3 светлая | material 3 light | theme.rs:674 — имя встроенной темы<br>lowercase, коротко<br>material(false): название светлой темы Material 3 (тёмная называется «material 3», без кириллицы) |
| core.theme.42 | _пример — все поля.json | _пример — все поля.json | theme.rs:742 — имя файла<br>как есть (имя файла)<br>EXAMPLE_FILE: файл-пример со всеми полями и пояснениями, создаётся в папке тем (ensure_example) |
| core.theme.43 | не прочитать {}: {e} | couldn't read {}: {e} | theme.rs:764 — ошибка чтения темы<br>lowercase, без ограничений<br>read_from: файл темы не читается с диска; {} — путь и причина |
| core.theme.44 |  — строка  |  — line  | theme.rs:773 — замена в тексте ошибки (пробелы по краям)<br>lowercase, без ограничений<br>read_from: русификация ошибки serde — «… at line 5 …» → «… — строка 5 …» |
| core.theme.45 | , столбец  | , column  | theme.rs:774 — замена в тексте ошибки (пробел в конце)<br>lowercase, без ограничений<br>read_from: русификация ошибки serde — «… column 3» → «, столбец 3» |
| core.theme.46 | «{file}» не прочитан: {m} | couldn't read «{file}»: {m} | theme.rs:775 — ошибка чтения темы<br>lowercase, без ограничений<br>read_from: JSON файла темы не разобрался; {} — имя файла и текст ошибки |
| core.theme.47 | не записать {}: {e} | couldn't write {}: {e} | theme.rs:827 — ошибка записи темы<br>lowercase, без ограничений<br>write_to: сохранение темы в файл не удалось; {} — путь и причина |
| core.theme.48 | тема | theme | theme.rs:884 — запасное имя файла<br>lowercase, коротко<br>slug: название пустое после очистки запрещённых знаков → файл называется «тема.json» |

### rust/core/src/net.rs (ID: core.net.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.net.01 | VPN/прокси {} ({}) не запущен | VPN/proxy {} ({}) isn't running | net.rs:44 — ошибка прокси (журнал задачи / пауза загрузки)<br>lowercase, без ограничений<br>Proxy::describe: локальный VPN/прокси (например 127.0.0.1:10808) не отвечает на TCP — загрузка ждёт, пока пользователь не включит VPN; {} — адрес и источник прокси |
| core.net.02 | прокси {} ({}) не отвечает | proxy {} ({}) is not responding | net.rs:46 — ошибка прокси (журнал задачи / пауза загрузки)<br>lowercase, без ограничений<br>Proxy::describe: удалённый прокси не отвечает на подключение |
| core.net.03 | системный прокси Windows | windows system proxy | net.rs:142 — подпись источника прокси<br>lowercase, коротко<br>source прокси, взятого из настроек Windows; подставляется в скобки сообщений describe() («прокси … (системный прокси Windows) не отвечает») |
| core.net.04 | сеть: | network: | net.rs:184 — маркер классификации<br>префикс-маркер (не UI)<br>элемент списка is_network_error: все сетевые ошибки http.rs начинаются с «сеть:» — по префиксу распознаётся обрыв связи и ставится повтор попытки |

### rust/core/src/http.rs (ID: core.http.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.http.01 | сеть: прокси {p}: {e} | network: proxy {p}: {e} | http.rs:169 — ошибка сети (журнал задачи)<br>lowercase, без ограничений<br>agent(): явно заданный прокси не принят (неправильный URL); запрос падает с этой ошибкой |
| core.http.02 | сеть: {} | network: {} | http.rs:224 — ошибка сети (журнал задачи)<br>lowercase, без ограничений<br>once(): сбой запроса ureq; {} — describe() («timed out», «connection reset…»); префикс «сеть:» даёт net::is_network_error повод повторить позже |
| core.http.03 | сеть: {e} | network: {e} | http.rs:228 — ошибка сети (журнал задачи)<br>lowercase, без ограничений<br>once(): ошибка чтения тела ответа; {} — текст io-ошибки |
| core.http.04 | непонятный ответ от {} | unexpected response from {} | http.rs:271 — ошибка разбора ответа (журнал задачи)<br>lowercase, без ограничений<br>json(): тело ответа не разобралось как JSON; {} — хост запроса |

### rust/core/src/vk.rs (ID: core.vk.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.vk.01 | трек VK по ссылке не поддерживается в этой версии программы | VK track links aren't supported in this build | vk.rs:31 — ошибка каскада (журнал задачи)<br>lowercase, без ограничений<br>VkBackend::by_id по умолчанию: запрос трека по ссылке vk.com/audio-…, когда реализация backend'а не переопределила метод |
| core.vk.02 | поиск в VK недоступен в этой версии программы | VK search is unavailable in this build | vk.rs:50 — ошибка каскада (журнал задачи)<br>lowercase, без ограничений<br>vk::search без установленного backend («невидимый браузер» не запущен) — источник VK пропускается, поиск идёт дальше |
| core.vk.03 | VK недоступен в этой версии программы | VK is unavailable in this build | vk.rs:58 — ошибка каскада (журнал задачи)<br>lowercase, без ограничений<br>vk::by_id без установленного backend |

### rust/core/src/yandex_acc.rs (ID: core.ya.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.ya.01 | Яндекс ответил непонятно | unexpected response from Yandex | yandex_acc.rs:61 — ошибка сети/API (журнал/окно входа)<br>lowercase, без ограничений<br>send(): ответ сервера не разобрался как JSON |
| core.ya.02 | Яндекс: {} | Yandex: {} | yandex_acc.rs:95 — ошибка входа (окно входа)<br>lowercase, без ограничений<br>parse_device_code_response: в ответе /device/code нет device_code; {} — error_description от Яндекса |
| core.ya.03 | не дал код | no code returned | yandex_acc.rs:96 — запасной текст ошибки входа<br>lowercase, коротко<br>тот же вызов: если error_description пуст, в «Яндекс: {}» подставляется «не дал код» |
| core.ya.04 | код истёк — запросите новый | code expired — request a new one | yandex_acc.rs:115 — ошибка входа (окно входа)<br>lowercase, без ограничений<br>device_poll: expired_token/access_denied — срок действия кода входа вышел или доступ отклонён |
| core.ya.05 | время на вход вышло — попробуйте ещё раз | sign-in timed out — try again | yandex_acc.rs:212 — ошибка входа (окно входа)<br>lowercase, без ограничений<br>login: пользователь не подтвердил код за expires_in секунд |
| core.ya.06 | нет входа в Яндекс Музыку | not signed in to Yandex Music | yandex_acc.rs:217 — ошибка API (журнал задачи)<br>lowercase, без ограничений<br>auth_get: токена нет (не входили или вышли) — запрос без авторизации невозможен |
| core.ya.07 | ошибка | error | yandex_acc.rs:227 — запасной текст ошибки API<br>lowercase, коротко<br>auth_get: у ответа есть поле error, но без message — подставляется «ошибка» |
| core.ya.08 | Яндекс: вход устарел — войдите снова ({msg}) | Yandex: session expired — sign in again ({msg}) | yandex_acc.rs:232 — ошибка API (журнал/окно входа)<br>lowercase, без ограничений<br>auth_get: session-expired/Unauthorized/not-allowed — сессия истекла, нужен повторный вход; {} — сообщение сервиса |
| core.ya.09 | Яндекс: {msg} | Yandex: {msg} | yandex_acc.rs:234 — ошибка API (журнал задачи)<br>lowercase, без ограничений<br>auth_get: прочая ошибка API; {} — сообщение сервиса |
| core.ya.10 | ключ любой длины | key can be any length | yandex_acc.rs:243 — panic-сообщение (expect)<br>только паника<br>file_info_sign: expect при инициализации HMAC; недостижимо на практике (ключ — константа) |
| core.ya.11 | Яндекс отдал только зашифрованный файл — такой не скачиваем | Yandex only returned an encrypted file — skipping it | yandex_acc.rs:277 — причина отказа (журнал каскада)<br>lowercase, без ограничений<br>file_url: transport не raw или есть ключ шифрования (encraw) — зашифрованную доставку программа не берёт, трек пропускается |
| core.ya.12 | Яндекс не дал ссылку на файл (нет подписки Плюс или трек недоступен) | Yandex didn't provide a file link (no Plus subscription or track unavailable) | yandex_acc.rs:284 — причина отказа (журнал каскада)<br>lowercase, без ограничений<br>file_url: в downloadInfo нет ссылки — без подписки Плюс или трек недоступен |

### rust/core/src/khinsider_agent.js (ID: core.agent.khinsider.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.agent.khinsider.01 | cloudflare показал проверку вместо страницы | Cloudflare returned a check instead of the page | khinsider_agent.js:84 — причина отказа (WebView входа)<br>lowercase, без ограничений<br>flushQueue: после автопрохода Cloudflare снова вернул 403/503 или челлендж вместо страницы; отложенный запрос получает error=cloudflare_expired с этим reason |
| core.agent.khinsider.02 | cloudflare ждёт интерактивную проверку (Turnstile) | Cloudflare is waiting for manual verification (Turnstile) | khinsider_agent.js:102 — причина отказа (WebView входа)<br>lowercase, без ограничений<br>boot: интерактивный Turnstile не исчез за 8 с ожидания; все отложенные запросы получают cloudflare_expired с этим reason — пользователь должен пройти проверку вручную |

### rust/core/src/spotify_agent.js (ID: core.agent.spotify.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.agent.spotify.01 | (трек\|песн) | (трек\|песн) | spotify_agent.js:22 — парсер страницы (регулярка)<br>подстрока регулярки (не UI)<br>totalFromHeader: часть регулярки «N трек/песен…» для подсчёта числа треков плейлиста по заголовку страницы (остальные альтернативы — song/track/item); при смене языка страницы Spotify счётчик не сработает — обновить вместе с локалью |
| core.agent.spotify.02 | на странице Spotify нет списка треков (плейлист закрыт или страница не загрузилась) | no tracklist on the Spotify page (private playlist or page didn't load) | spotify_agent.js:66 — ошибка в окне WebView<br>lowercase, без ограничений<br>run(): за ~40 с ожидания строка треклиста так и не появилась — плейлист приватный или страница не загрузилась; отдаётся в error и виден пользователю |

### rust/core/src/vk_agent.js (ID: core.agent.vk.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| core.agent.vk.01 | нет входа в VK | not signed in to VK | vk_agent.js:110, 123 — ошибка в окне WebView (входа)<br>lowercase, коротко<br>__vgdSearch и __vgdById: на странице vk.com нет vkApi (пользователь не вошёл) — запрос отвечает error «нет входа в VK», окно входа предлагает войти |

## 9. Core source modules — Bandcamp, Deezer, Internet Archive, KHInsider and lossless gateways

### rust/core/src/bandcamp_dl.rs — ID: src.bandcamp.*

#### Поиск и резолвер списков

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.bandcamp.skip.01 | релиз платный (не куплен и не $0) | paid release (neither purchased nor $0) | bandcamp_dl.rs:30 — константа `PAID_SKIP_REASON` (причина отказа/скипа)<br>причина отказа, нижний регистр, короткая<br>Константа пишется в `CascadeAttempt` «как есть» (статус `skipped`): быстрый поиск каскада отсёк платный некупленный релиз по странице кандидата без скачивания превью. Повтор в тесте :1514. |
| src.bandcamp.log.01 | Bandcamp: список треков беру со страницы релиза {target} | Bandcamp: getting the tracklist from release page {target} | bandcamp_dl.rs:768–770 — лог (resolve_list)<br>лог, lowercase, без ограничений<br>Резолвер получил ссылку на страницу скачивания: список треков берётся со страницы самого релиза (`page_url` из data-blob); {target} — URL страницы релиза. |
| src.bandcamp.err.01 | Bandcamp: страница не найдена (релиз удалён или ссылка неверная) | Bandcamp: page not found (release removed or link is invalid) | bandcamp_dl.rs:434 — причина отказа (fetch_req)<br>причина отказа, нижний регистр<br>HTTP 404 при загрузке любой страницы Bandcamp: релиз удалён либо ссылка неверна. |
| src.bandcamp.err.02 | Bandcamp: страница скачивания не отдала данных (ссылка устарела) | Bandcamp: download page returned no data (link expired) | bandcamp_dl.rs:758 — причина отказа (resolve_list)<br>причина отказа, нижний регистр<br>На странице скачивания нет атрибута `data-blob` — ссылка на скачивание устарела. |
| src.bandcamp.err.03 | Bandcamp: на странице скачивания нет релиза | Bandcamp: no release on the download page | bandcamp_dl.rs:762 — причина отказа (resolve_list)<br>причина отказа, нижний регистр<br>В data-blob массив `digital_items` пуст — релиза на странице скачивания нет. |
| src.bandcamp.err.04 | Bandcamp: на странице скачивания нет ссылки на релиз | Bandcamp: no release link on the download page | bandcamp_dl.rs:766 — причина отказа (resolve_list)<br>причина отказа, нижний регистр<br>В digital_items[0] нет поля `page_url` — не с чего взять список треков. |
| src.bandcamp.err.05 | Bandcamp: страница не похожа на трек или альбом (удалён, закрыт или не тот адрес) | Bandcamp: page doesn't look like a track or album (removed, private or wrong link) | bandcamp_dl.rs:783, 797 — причина отказа (fetch_tralbum, fetch_tralbum_fast)<br>причина отказа, нижний регистр<br>Парсер `parse_tralbum` не нашёл ни data-tralbum, ни JSON-LD/мет: страница чужая, релиз удалён или закрыт (два места, одинаковый текст). |
| src.bandcamp.err.06 | Bandcamp: на странице «{}» нет треков (релиз удалён или закрыт) | Bandcamp: no tracks on «{}» (release removed or private) | bandcamp_dl.rs:805 — причина отказа (list_from)<br>причина отказа, нижний регистр<br>Разобранная страница не содержит треков; {} — название релиза, а без него — адрес страницы. |
| src.bandcamp.note.01 | Bandcamp отдаёт FLAC только бесплатным ($0) релизам и после входа; у этого альбома звук будет искаться в обычных источниках. | Bandcamp only serves FLAC for free ($0) releases and when signed in; looking for audio for this album on the usual sources. | bandcamp_dl.rs:840 — примечание (note) к списку альбома<br>примечание, полное предложение<br>Альбом не $0 и вход в Bandcamp не выполнен: FLAC недоступен, звук будет искаться каскадом в обычных (lossy) источниках. |
| src.bandcamp.note.02 | Bandcamp отдаёт FLAC только бесплатным ($0) релизам и после входа; звук будет искаться в обычных источниках. | Bandcamp only serves FLAC for free ($0) releases and when signed in; looking for audio on the usual sources. | bandcamp_dl.rs:879 — примечание (note) к списку одиночного трека<br>примечание, полное предложение<br>То же для отдельного трека: страница не содержит скачивания, вход не выполнен. |

#### Попытки, вход и отказы

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.bandcamp.warn.01 | Bandcamp: в файле аккаунта нет кук — запрашиваю без входа. | Bandcamp: no cookies in the account file — requesting without signing in. | bandcamp_dl.rs:423 — лог-предупреждение (with_cookies_flag)<br>лог, lowercase, без ограничений<br>Вход включён (`bc_acc`), но из cookies-файла accounts/bandcamp.txt куки не прочитались — запрос уходит без входа, купленные релизы не откроются. |
| src.bandcamp.err.07 | Bandcamp: у релиза нет страницы скачивания (не $0 и не куплен) | Bandcamp: no download page for this release (neither $0 nor purchased) | bandcamp_dl.rs:1008 — причина отказа (download_flac_inner)<br>причина отказа, нижний регистр<br>Попытка скачать FLAC с Bandcamp, но у релиза отсутствует страница скачивания: он платный и не куплен. |
| src.bandcamp.err.08 | Bandcamp: на странице скачивания нет lossless-формата (только mp3) | Bandcamp: download page offers no lossless format (MP3 only) | bandcamp_dl.rs:1018 — причина отказа (download_flac_inner)<br>причина отказа, нижний регистр<br>В data-blob нет ни flac, ни alac/wav/aiff — lossless-ссылку извлечь не удалось. |

#### Файлы и архивы

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.bandcamp.log.02 | Bandcamp: качаю {} с {}{} | Bandcamp: downloading {} from {}{} | bandcamp_dl.rs:1025–1027 — лог (download_flac_inner)<br>лог, lowercase; {} — формат (FLAC/ALAC/WAV/AIFF), {} — хост<br>Начало скачивания lossless-файла со страницы скачивания Bandcamp. |
| src.bandcamp.log.03 |  (ZIP альбома) |  (album ZIP) | bandcamp_dl.rs:1028 — лог (довеска к log.02)<br>лог, начинается с пробела<br>Добавляется к «качаю …», когда по ссылке идёт ZIP всего альбома, а не одиночный файл трека. |
| src.bandcamp.err.09 | Bandcamp: не создать папку: {e} | Bandcamp: couldn't create folder: {e} | bandcamp_dl.rs:1022 — ошибка (download_flac_inner)<br>ошибка, {e} — текст ОС<br>Не создалась временная папка `.bandcamp_tmp` рядом с местом назначения. |
| src.bandcamp.err.10 | Bandcamp: файл отдал код {status} | Bandcamp: file request returned {status} | bandcamp_dl.rs:1038 — ошибка (download_flac_inner)<br>ошибка, {status} — HTTP-код<br>Скачивание lossless-файла вернуло код, отличный от 200; файл удалён. |
| src.bandcamp.err.11 | Bandcamp: не открыть архив: {e} | Bandcamp: couldn't open archive: {e} | bandcamp_dl.rs:1077 — ошибка (unzip_flacs)<br>ошибка, {e} — текст ОС<br>ZIP-архив альбома не открылся как файл. |
| src.bandcamp.err.12 | Bandcamp: архив не читается: {e} | Bandcamp: couldn't read archive: {e} | bandcamp_dl.rs:1078, 1107 — ошибка (unzip_flacs)<br>ошибка, {e} — текст zip-крейта<br>ZIP не читается как архив (оба места — одинаковый текст): при открытии и при повторном чтении выбранной записи. |
| src.bandcamp.err.13 | Bandcamp: в архиве нет FLAC-файлов | Bandcamp: no FLAC files in archive | bandcamp_dl.rs:1089 — причина отказа (unzip_flacs)<br>причина отказа, нижний регистр<br>В ZIP альбома не нашлось ни одного `.flac` — трек из него не взять. |
| src.bandcamp.err.14 | Bandcamp: странное имя файла в архиве | Bandcamp: unexpected filename in archive | bandcamp_dl.rs:1111 — ошибка (unzip_flacs)<br>ошибка, нижний регистр<br>У выбранной записи ZIP не извлекается безопасное имя файла. |
| src.bandcamp.err.15 | Bandcamp: не записать {}: {e} | Bandcamp: couldn't write {}: {e} | bandcamp_dl.rs:1114 — ошибка (unzip_flacs)<br>ошибка; {} — путь файла, {e} — текст ОС<br>Не удалось создать/записать распакованный FLAC во временную папку. |
| src.bandcamp.err.16 | Bandcamp: не распаковать архив: {e} | Bandcamp: couldn't extract archive: {e} | bandcamp_dl.rs:1116 — ошибка (unzip_flacs)<br>ошибка, {e} — текст ОС<br>Обрыв при копировании данных из ZIP в файл. |
| src.bandcamp.err.17 | Bandcamp: файл не похож на {ext} | Bandcamp: file doesn't look like {ext} | bandcamp_dl.rs:1136 — ошибка (check_magic)<br>ошибка; {ext} — flac/wav/aiff/m4a<br>Магия скачанного файла не соответствует запрошенному формату — файл мусор, удалён. |

#### Прочее (только тесты — в журнал не попадает)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.bandcamp.test.01 | только прослушивание | streaming only | bandcamp_dl.rs:1170 — тест-данные (FALLBACK_HTML)<br>только тесты<br>Текст в тестовом HTML-фрагменте страницы (проверка фоллбэка og:title). |
| src.bandcamp.test.02 | пусто | empty | bandcamp_dl.rs:1284 — тест-данные<br>только тесты<br>Тело постороннего HTML в тесте «parse_tralbum → None». |
| src.bandcamp.test.03 | # комментарий пропускается | # comment is skipped | bandcamp_dl.rs:1310 — тест-данные<br>только тесты<br>Строка тестового cookies-файла, проверка пропуска комментариев. |
| src.bandcamp.test.04 | нет-такого-файла | no-such-file | bandcamp_dl.rs:1318 — тест-данные<br>только тесты<br>Несуществующий путь в тесте cookie_header. |
| src.bandcamp.test.05 | привет | hello | bandcamp_dl.rs:1326 — тест-данные<br>только тесты<br>Нечисловая строка в тесте parse_mmss. |
| src.bandcamp.test.06 | ничего | nothing | bandcamp_dl.rs:1418 — тест-данные<br>только тесты<br>Пустая выдача поиска в тесте parse_search_results. |
| src.bandcamp.test.07 | нет такого | no such item | bandcamp_dl.rs:1395 — тест-данные<br>только тесты<br>Название трека, которого нет в ZIP (проверка выбора первого FLAC). |
| src.bandcamp.test.08 | платный релиз FLAC не отдаёт: {t:?} | paid release doesn't provide FLAC: {t:?} | bandcamp_dl.rs:1470 — сообщение assert!<br>только тесты<br>Текст падения теста mp3_128_preview_lands_in_track_preview_url. |
| src.bandcamp.test.09 | релиз платный (не куплен и не $0) | paid release (neither purchased nor $0) | bandcamp_dl.rs:1514 — сравнение в тесте<br>только тесты<br>Повтор константы PAID_SKIP_REASON в тесте paid_track_is_skipped_instantly (одна строка с skip.01). |
| src.bandcamp.test.10 | guard убрал .bandcamp_tmp | guard removed .bandcamp_tmp | bandcamp_dl.rs:1573 — сообщение assert!<br>только тесты<br>Текст падения теста tmp_guard_removes_bandcamp_tmp. |
| src.bandcamp.test.11 | D:\Музыка / D:\Музыка\.bandcamp_tmp | D:\Музыка / D:\Музыка\.bandcamp_tmp | bandcamp_dl.rs:1586–1587 — тест-данные<br>только тесты<br>Путь в тесте tmp_dir_is_hidden_folder_near_dir. |

### rust/core/src/deezer_dl.rs — ID: src.deezer.*

#### Пул ARL-токенов (пул аккаунтов)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.deezer.pool.01 | Deezer: рабочих ARL-токенов нет — не удалось найти публичные (можно задать свой источник через set_feeds) | Deezer: no working ARL tokens — couldn't find public tokens (set a custom feed with set_feeds) | deezer_dl.rs:642 — ошибка (ArlPool::credentials)<br>ошибка пула, полное предложение<br>Пул пуст после проверки и поиска в фидах: рабочих токенов нет ни в кеше, ни в публичных списках — скачивание невозможно. |
| src.deezer.pool.02 | ARL не работает: {e} | ARL token didn't work: {e} | deezer_dl.rs:721 — ошибка (ArlPool::try_each)<br>ошибка, {e} — причина смерти токена<br>Токен признан мёртвым (квота/авторизация) и выброшен из пула; {e} — исходная причина. |
| src.deezer.pool.03 | Deezer: ни один ARL не сработал | Deezer: none of the ARL tokens worked | deezer_dl.rs:728 — ошибка (ArlPool::try_each)<br>ошибка, нижний регистр<br>Все токены пула перебраны — ни один не дал результата и причин не осталось. |
| src.deezer.pool.04 | не похоже на ARL (нужно 192 шестнадцатеричных знака) | invalid ARL (expected 192 hex characters) | deezer_dl.rs:843 — ошибка (validate_arl)<br>ошибка, нижний регистр<br>Проверяемая строка не похожа на ARL-токен: не 192 hex-знака (ручное добавление или пул). |
| src.deezer.pool.05 | Deezer отклонил токен ({status}) | Deezer rejected the token ({status}) | deezer_dl.rs:854 — ошибка (validate_arl)<br>ошибка; {status} — HTTP-код<br>gw-light ответил 401/403 на токен — ARL недействителен. |
| src.deezer.pool.06 | токен не входит в аккаунт | token didn't sign in | deezer_dl.rs:862 — ошибка (validate_arl)<br>ошибка, нижний регистр<br>В ответе getUserData USER_ID == 0 — токен не привязан к аккаунту. |
| src.deezer.pool.07 | в ответе нет license_token | response is missing license_token | deezer_dl.rs:869 — ошибка (validate_arl)<br>ошибка, нижний регистр<br>Живой токен, но Deezer не отдал license_token — скачивание через media невозможно. |

#### Поиск трека

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.deezer.search.01 | Deezer: неверный номер трека | Deezer: invalid track ID | deezer_dl.rs:1000 — причина отказа (resolve_id, Query::Id)<br>причина отказа, нижний регистр<br>В запросе sng_id ≤ 0 — номер трека некорректен. |
| src.deezer.search.02 | Deezer: не похоже на ISRC (12 знаков) | Deezer: invalid ISRC (12 characters) | deezer_dl.rs:1004 — причина отказа (resolve_id, Query::Isrc)<br>причина отказа, нижний регистр<br>Строка ISRC не 12 алфанумерических знаков после чистки. |
| src.deezer.search.03 | Deezer: трек с ISRC {isrc} не найден | Deezer: track with ISRC {isrc} not found | deezer_dl.rs:1008 — причина отказа (resolve_id)<br>причина отказа; {isrc} — код ISRC<br>Открытый API не вернул id для ISRC. |
| src.deezer.search.04 | Deezer: пустой поиск | Deezer: empty search | deezer_dl.rs:1019 — причина отказа (resolve_id, Query::Search)<br>причина отказа, нижний регистр<br>И «исполнитель», и «название» пусты — искать нечего. |
| src.deezer.search.05 | Deezer: по поиску ничего не нашлось | Deezer: no match for search | deezer_dl.rs:1025 — причина отказа (resolve_id)<br>причина отказа, нижний регистр<br>Выдача /search пуста — совпадений в каталоге Deezer нет. |
| src.deezer.net.01 | непонятный ответ от {} | unexpected response from {} | deezer_dl.rs:947 — ошибка (api_get)<br>ошибка; {} — хост<br>Открытый API вернул не-JSON ответ. |

#### Скачивание и расшифровка

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.deezer.log.01 | Deezer: качаю {sng_id} — {} ({}) | Deezer: downloading {sng_id} — {} ({}) | deezer_dl.rs:1135–1139 — лог (download_with)<br>лог, lowercase; {} — «исполнитель — название», {} — lossless/mp3<br>Начало скачивания: номер трека, что качаем, выбранный режим качества. |
| src.deezer.log.02 | Deezer: запрашиваю {fmt} ({})… | Deezer: requesting {fmt} ({})… | deezer_dl.rs:1150–1153 — лог (download_with)<br>лог, lowercase; {fmt} — FLAC/MP3_320/MP3_128<br>Перед каждым запросом ссылки на файл в переборе форматов. |
| src.deezer.log.03 | Deezer: готово — {} ({actual}) | Deezer: done — {} ({actual}) | deezer_dl.rs:1162–1165 — лог (download_with)<br>лог, lowercase; {actual} — реальный формат ответа<br>Файл скачан, расшифрован и проверен — успех. |
| src.deezer.media.01 | media отклонил токен ({status}) | media rejected the token ({status}) | deezer_dl.rs:1057 — причина отказа Dead (media_url)<br>причина отказа; {status} — HTTP-код<br>media.deezer.com ответил 401/403 — токен/права умерли, нужен следующий ARL. |
| src.deezer.media.02 | ошибка media | media error | deezer_dl.rs:1060 — причина отказа (media_url, дефолт сообщения)<br>причина отказа, нижний регистр<br>В массиве errors нет поля message — берётся этот запасной текст; далее классифицируется по коду. |
| src.deezer.media.03 | media: {msg} (код {code}) | media: {msg} (code {code}) | deezer_dl.rs:1069, 1071 — причина отказа Dead/Try (media_url)<br>причина отказа; {msg} — сообщение сервиса, {code} — код ошибки<br>Сервис вернул ошибку: код 2002/quota/unauthorized/expire/invalid → Dead (менять токен), иначе Try (формат недоступен). Два места, одинаковый текст. |
| src.deezer.media.04 | media: пустой ответ | media: empty response | deezer_dl.rs:1075 — причина отказа Try (media_url)<br>причина отказа, нижний регистр<br>В ответе media нет массива data. |
| src.deezer.media.05 | формат не выдаётся | format unavailable | deezer_dl.rs:1080 — причина отказа Try (media_url)<br>причина отказа, нижний регистр<br>Массив data/media пуст — шлюз не отдал ни одной записи с потоком. |
| src.deezer.media.06 | в ответе нет ссылки на файл | no file link in response | deezer_dl.rs:1089 — причина отказа Try (media_url)<br>причина отказа, нижний регистр<br>В sources нет ни одного URL потока. |
| src.deezer.net.02 | сеть: {} / сеть: {e} | network: {} / network: {e} | deezer_dl.rs:929, 937, 1198, 1213 — ошибка сети (post_json, stream_to_file)<br>ошибка; префикс «сеть:», {} — текст ureq<br>Сбой сети при POST gw-light/media или при чтении потока (одинаковый формат, четыре места). |
| src.deezer.net.03 | сеть: файл отдал код {status} | network: file request returned {status} | deezer_dl.rs:1201 — ошибка (stream_to_file)<br>ошибка; {status} — HTTP-код<br>Поток файла ответил не-2xx кодом. |
| src.deezer.err.01 | Deezer ответил непонятно ({}): {} | unexpected Deezer response ({}): {} | deezer_dl.rs:939 — ошибка (post_json)<br>ошибка; {} — HTTP-код, {} — первые 120 знаков тела<br>Ответ gw-light/media не разобрался как JSON — в журнал попадает начало ответа. |
| src.deezer.err.02 | ни один формат не выдался | none of the formats were available | deezer_dl.rs:1182 — причина отказа (download_with)<br>причина отказа, нижний регистр<br>Перебор FLAC/MP3_320 (или MP3_320/MP3_128) кончился без единой удачной ссылки. |
| src.deezer.err.03 | Deezer: пришёл пустой файл | Deezer: received an empty file | deezer_dl.rs:1260 — ошибка (fetch_decrypt)<br>ошибка, нижний регистр<br>Скачанный .part имеет 0 байт — удалён. |
| src.deezer.err.04 | Deezer: файл не похож на звук — расшифровка не удалась | Deezer: file doesn't look like audio — decryption failed | deezer_dl.rs:1288 — ошибка (check_magic)<br>ошибка, нижний регистр<br>Первые байты не «fLaC» и не ID3/синхробайт MP3 — Blowfish-расшифровка дала мусор, файл удалён. |
| src.deezer.label.01 | трек | track | deezer_dl.rs:1297 — человекочитаемая подпись (display)<br>подпись файла/журнала, одно слово<br>Резерв названия, когда и исполнитель, и название неизвестны: вместо «исполнитель — название» пишется «трек». |

#### Прочее (только тесты — в журнал не попадает)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.deezer.test.01 | длина {len} | length {len} | deezer_dl.rs:1433, 1435 — сообщение assert<br>только тесты<br>Текст падения теста cbc_roundtrip. |
| src.deezer.test.02 | текст <code>{}</code> … / * токен: … / - короткий: … / - длинный: … / - не hex: … | text <code>{}</code> … / * token: … / - too short: … / - too long: … / - not hex: … | deezer_dl.rs:1494–1500 — тест-данные (feed-текст)<br>только тесты<br>Синтетический текст фида с русскими словами для проверки extract_arls. |

### rust/core/src/ia_dl.rs — ID: src.ia.*

#### Поиск и раздачи

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.ia.err.01 | раздача Internet Archive недоступна или её нет | Internet Archive item unavailable or not found | ia_dl.rs:341 — причина отказа (parse_item / fetch_item)<br>причина отказа, нижний регистр<br>В ответе `metadata/<identifier>` нет заголовка раздачи — identifier не существует или метаданные пусты. |
| src.ia.err.02 | в раздаче Internet Archive нет FLAC-файлов | no FLAC files in Internet Archive item | ia_dl.rs:685 — причина отказа (item_list)<br>причина отказа, нижний регистр<br>Раздача разобрана, но FLAC-файлов в ней нет — список треков не собрать. |

#### Скачивание файлов

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.ia.err.03 | Internet Archive: файл отдал код {status} | Internet Archive: file request returned {status} | ia_dl.rs:729 — ошибка (download)<br>ошибка; {status} — HTTP-код<br>Скачивание FLAC/WAV-файла раздачи вернуло код, отличный от 200; файл удалён. |
| src.ia.err.04 | Internet Archive: файл не похож на {} | Internet Archive: file doesn't look like {} | ia_dl.rs:741–744 — ошибка (download)<br>ошибка; {} — WAV или FLAC<br>Магия скачанного файла не совпала с ожидаемой (RIFF у .wav, fLaC у остальных) — файл удалён. |

#### Прочее (только тесты — в журнал не попадает)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.ia.test.01 | без identifier — не берётся | no identifier — skip | ia_dl.rs:1077 — тест-данные (JSON)<br>только тесты<br>Документ выдачи без identifier в тесте parse_search. |
| src.ia.test.02 | префикс «Исполнитель - Альбом - NN» отбрасывается | strip the «Artist - Album - NN» prefix | ia_dl.rs:1235 — сообщение assert_eq!<br>только тесты<br>Текст падения теста combat_album_title_is_not_the_track. |
| src.ia.test.03 | Увула | Увула | ia_dl.rs:1360 — тест-данные (исполнитель)<br>только тесты<br>Кириллический исполнитель в тесте combat_unrelated_title_and_artist_is_rejected. |
| src.ia.test.04 | Сёрф - Live | Сёрф - Live | ia_dl.rs:1361 — тест-данные (название)<br>только тесты<br>Кириллическое название в том же тесте. |
| src.ia.test.05 | а-б.flac | а-б.flac | ia_dl.rs:1434 — тест-данные (имя файла)<br>только тесты<br>Проверка %-кодирования кириллицы в URL скачивания (это URL-параметр, не сообщение). |

### rust/core/src/khinsider_dl.rs — ID: src.khinsider.*

#### Доступ: Cloudflare и невидимый браузер

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.khinsider.cf.01 | Cloudflare блокирует прямой запрос — используйте расширение VGD в браузере | Cloudflare is blocking direct requests — use the VGD browser extension | khinsider_dl.rs:53 — причина отказа (cloudflare_block)<br>причина отказа, полное предложение, «вы»-форма<br>Прямой HTTP-запрос получил 403/503 или страницу «Just a moment…»/cf-mitigated/cf-chl/cf-turnstile: нужна проверка Cloudflare в браузере пользователя, откуда страницы забирает расширение VGD. Повтор в тесте :1170. |
| src.khinsider.cf.02 | проверка Cloudflare устарела — пройдите её заново в настройках | Cloudflare check expired — verify again in settings | khinsider_dl.rs:262 — ошибка (page_html_net)<br>ошибка, полное предложение, «вы»-форма<br>Агент (браузер с куками) вернул `cloudflare_expired`: сессия проверки истекла, нужно повторить проверку Cloudflare в настройках программы. |

#### Разбор страниц альбома и трека

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.khinsider.err.01 | альбома нет на KHInsider (удалён или ссылка неверная) | album not found on KHInsider (removed or invalid link) | khinsider_dl.rs:548 — причина отказа (parse_album)<br>причина отказа, нижний регистр<br>На странице альбома найден признак «No such album» — альбом удалён или ссылка неверна. |
| src.khinsider.err.02 | страница KHInsider не похожа на альбом | KHInsider page doesn't look like an album | khinsider_dl.rs:552 — причина отказа (parse_album)<br>причина отказа, нижний регистр<br>Нет заголовка `<h2>` или таблицы `songlist` — это не страница альбома (в т. ч. страница Cloudflare без явных признаков). |
| src.khinsider.err.03 | трека нет на KHInsider | track not found on KHInsider | khinsider_dl.rs:691 — причина отказа (parse_track_page)<br>причина отказа, нижний регистр<br>Страница трека содержит «No such song» / «Page not found». |
| src.khinsider.err.04 | на странице трека нет прямых ссылок на файлы | no direct file links on the track page | khinsider_dl.rs:707 — причина отказа (parse_track_page)<br>причина отказа, нижний регистр<br>На странице трека не нашлось ни одной ссылки с путём `/soundtracks/…` или `/ost/…` и расширением mp3/flac/wav/ogg/opus. |

#### Скачивание файлов

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.khinsider.err.05 | KHInsider: файл отдал код {status} | KHInsider: file request returned {status} | khinsider_dl.rs:845 — ошибка (download)<br>ошибка; {status} — HTTP-код<br>Скачивание файла по прямой ссылке вернуло код, отличный от 200; файл удалён. |
| src.khinsider.err.06 | KHInsider: файл не похож на {ext} | KHInsider: file doesn't look like {ext} | khinsider_dl.rs:867 — ошибка (check_magic)<br>ошибка; {ext} — flac/mp3<br>Магия скачанного файла не «fLaC» и не ID3/синхробайт — файл мусор, удалён. |

#### Прочее (только тесты — в журнал не попадает)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.khinsider.test.01 | альбома нет на KHInsider (удалён или ссылка неверная) | album not found on KHInsider (removed or invalid link) | khinsider_dl.rs:990 — сравнение в тесте<br>только тесты<br>Повтор err.01 в тесте album_page_without_flac_and_missing_album (одна строка). |
| src.khinsider.test.02 | Cloudflare блокирует прямой запрос — используйте расширение VGD в браузере | Cloudflare is blocking direct requests — use the VGD browser extension | khinsider_dl.rs:1170 — сравнение в тесте<br>только тесты<br>Повтор cf.01 в тесте cloudflare_pages_give_explicit_hint (одна строка). |
| src.khinsider.test.03 | cf-turnstile интерактивная проверка | cf-turnstile interactive check | khinsider_dl.rs:1191 — тест-данные (HTML)<br>только тесты<br>Тестовый фрагмент страницы с виджетом Cloudflare. |
| src.khinsider.test.04 | привет | hello | khinsider_dl.rs:1206 — тест-данные<br>только тесты<br>Нечисловая строка в тесте parse_mmss. |
| src.khinsider.test.05 | не json | not json | khinsider_dl.rs:1256 — тест-данные<br>только тесты<br>Мусор в state-файле, проверка fallback «none». |
| src.khinsider.test.06 | что-то другое | something else | khinsider_dl.rs:1258, 1259 — тест-данные<br>только тесты<br>Чужое значение state в тесте read_state_at. |
| src.khinsider.test.07 | альбом | album | khinsider_dl.rs:1286 — тест-данные (HTML)<br>только тесты<br>Заголовок синтетической страницы альбома в тесте кэша. |
| src.khinsider.test.08 | второй запрос страницы альбома должен идти в кэш | second album page request should hit the cache | khinsider_dl.rs:1295 — сообщение assert_eq!<br>только тесты<br>Текст падения теста album_page_cached_no_second_network_call. |
| src.khinsider.test.09 | кэш-попадание отдаёт тот же html | a cache hit returns the same html | khinsider_dl.rs:1297 — сообщение assert_eq!<br>только тесты<br>Текст падения того же теста. |
| src.khinsider.test.10 | повторный поиск — из кэша, без сети | repeat search — served from cache, no network request | khinsider_dl.rs:1318 — сообщение assert_eq!<br>только тесты<br>Текст падения теста search_query_cached_no_second_network_call. |
| src.khinsider.test.11 | другой запрос | different request | khinsider_dl.rs:1320 — тест-данные (запрос)<br>только тесты<br>Второй поисковый запрос в тесте кэша поиска. |

### rust/core/src/lossless_gw.rs — ID: src.lossless.*

#### Пул шлюзов («турнир»)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.lossless.pool.01 | шлюзы lossless не заданы | lossless gateways not configured | lossless_gw.rs:304 — ошибка (GatewayPool::try_each)<br>ошибка, нижний регистр<br>Список шлюзов пуст (env и встроенный список дали ноль экземпляров) — перебор не начинался. |
| src.lossless.pool.02 | все шлюзы lossless на кулдауне — позже попробую снова | all lossless gateways are on cooldown — will retry later | lossless_gw.rs:315 — ошибка (GatewayPool::try_each)<br>ошибка, нижний регистр<br>Все экземпляры болеют и лежат на кулдауне — попытки не начаты, источнику предлагается повтор позже. |
| src.lossless.pool.03 | ни один шлюз не ответил | none of the gateways responded | lossless_gw.rs:317 — ошибка (GatewayPool::try_each, дефолт итога)<br>ошибка, нижний регистр<br>Запасной итог, если ни один шлюз не заполнил свою причину; далее дополняется «{base}: {причина}». |

#### Разбор ответов и манифесты Tidal

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.lossless.manifest.01 | неизвестный тип манифеста: {mime} | unknown manifest type: {mime} | lossless_gw.rs:804 — ошибка (decode_manifest)<br>ошибка; {mime} — MIME-тип<br>base64-манифест с чужим mime (не `application/vnd.tidal.bts`) — не манифест Tidal. |
| src.lossless.manifest.02 | манифест не в base64: {e} | manifest isn't base64: {e} | lossless_gw.rs:806 — ошибка (decode_manifest)<br>ошибка; {e} — текст base64-крейта<br>Манифест не декодируется из base64. |
| src.lossless.manifest.03 | манифест не json: {e} | manifest isn't json: {e} | lossless_gw.rs:809 — ошибка (decode_manifest)<br>ошибка; {e} — текст serde_json<br>Декодированный манифест не разбирается как JSON. |
| src.lossless.manifest.04 | в манифесте нет urls | missing urls in manifest | lossless_gw.rs:813 — ошибка (decode_manifest)<br>ошибка, нижний регистр<br>В JSON манифеста нет массива `urls` со ссылками на поток. |
| src.lossless.manifest.05 | не распознана base64-запись | unrecognized base64 data | lossless_gw.rs:835 — ошибка (b64_decode)<br>ошибка, нижний регистр<br>Ни одна из четырёх base64-вариаций (std/url-safe, с паддингом и без) не подошла. |
| src.lossless.skip.01 | в массиве ответа нет ссылок | no links in response array | lossless_gw.rs:856 — Skip (extract_stream_urls)<br>Skip-причина, нижний регистр<br>Ответ — массив записей, но ни в одной нет ссылки на поток; пишется как итог перебора. |
| src.lossless.skip.02 | в манифесте нет ссылок | no links in manifest | lossless_gw.rs:878 — Skip (extract_stream_urls)<br>Skip-причина, нижний регистр<br>Манифест распознался, но список ссылок пуст. |
| src.lossless.skip.03 | в ответе нет ссылки на поток | no stream URL in response | lossless_gw.rs:893 — Skip (extract_stream_urls)<br>Skip-причина, нижний регистр<br>В ответе шлюза не нашлось ни `urls`, ни `url`/`audioUrl`/`flacUrl`/`playUrl` — на этом шлюзе трека нет. |
| src.lossless.skip.04 | нет адресов запроса | no request endpoints | lossless_gw.rs:1047 — Skip (fetch_json_any, дефолт)<br>Skip-причина, нижний регистр<br>Запасная причина, когда список вариантов адресов пуст. |

#### Скачивание и проверка файлов

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.lossless.file.01 | скачанный файл не открылся | couldn't open downloaded file | lossless_gw.rs:958 — Skip (validate_file)<br>Skip-причина, нижний регистр<br>Готовый файл не открылся для проверки магии; файл убирается вызывающим. |
| src.lossless.file.02 | файл короче 12 байт ({got}) | file is shorter than 12 bytes ({got}) | lossless_gw.rs:963 — Skip (validate_file)<br>Skip-причина; {got} — число байт<br>Скачано слишком мало, чтобы проверить контейнер. |
| src.lossless.file.03 | mp4-контейнер без alac — это aac | mp4 container without alac — contains aac | lossless_gw.rs:976 — Skip (validate_file)<br>Skip-причина, нижний регистр<br>В первых 64 КБ mp4 нет кодека ALAC — внутри AAC, модуль его не принимает. |
| src.lossless.file.04 | это не FLAC (html-страница шлюза или другой контейнер) | not FLAC (gateway HTML page or a different container) | lossless_gw.rs:978–980 — Skip (validate_file)<br>Skip-причина, нижний регистр<br>Первые байты не fLaC и не mp4: шлюз отдал html-страницу (ошибку/Cloudflare) или чужой контейнер. |
| src.lossless.status.01 | шлюз отказал ({code}) | gateway rejected the request ({code}) | lossless_gw.rs:1006 — Cooldown (classify_status)<br>Cooldown-причина; {code} — HTTP-код<br>Шлюз ответил 403/429 — болен, уходит на кулдаун, запрос идёт к следующему. |
| src.lossless.status.02 | ошибка шлюза ({c}) | gateway error ({c}) | lossless_gw.rs:1007 — Cooldown (classify_status)<br>Cooldown-причина; {c} — HTTP-код<br>Ответ 5xx — шлюз болен. |
| src.lossless.status.03 | нет данных ({code}) | no data ({code}) | lossless_gw.rs:1008 — Skip (classify_status)<br>Skip-причина; {code} — HTTP-код<br>404/410 — на этом шлюзе трека нет, кулдаун не ставится. |
| src.lossless.status.04 | код {c} | code {c} | lossless_gw.rs:1009 — Skip (classify_status)<br>Skip-причина; {c} — HTTP-код<br>Прочие коды — «здесь нет», следующая точка. |
| src.lossless.status.05 | html вместо json — Cloudflare у {} | html instead of json — Cloudflare on {} | lossless_gw.rs:1032–1035 — Cooldown (fetch_json)<br>Cooldown-причина; {} — хост шлюза<br>200 с html в теле — перед шлюзом Cloudflare, экземпляр болен. |
| src.lossless.status.06 | не json: {e} | not json: {e} | lossless_gw.rs:1038 — Skip (fetch_json)<br>Skip-причина; {e} — текст serde_json<br>Ответ 2xx, но не разбирается как JSON — несовместимый диалект шлюза. |
| src.lossless.feed.01 | фид вернул код {} | feed returned {} | lossless_gw.rs:1069 — ошибка (fetch_text)<br>ошибка; {} — HTTP-код<br>Фид списков инстантов ответил не-2xx; ошибка глотается, фид пропускается до следующего обновления. |

#### Прочее (только тесты — в журнал не попадает)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.lossless.test.01 | не-base64!!! | not-base64!!! | lossless_gw.rs:1186 — тест-данные<br>только тесты<br>Мусор вместо base64 в тесте decode_manifest. |
| src.lossless.test.02 | поиск Monochrome первым | search Monochrome first | lossless_gw.rs:1249 — сообщение assert_eq!<br>только тесты<br>Текст падения теста monochrome_dialect_urls_first. |
| src.lossless.test.03 | amazon не берём | skip amazon | lossless_gw.rs:1285 — сообщение assert!<br>только тесты<br>Текст падения теста parse_instance_feed_shapes. |
| src.lossless.test.04 | повтор не дублируется | duplicates are skipped | lossless_gw.rs:1321 — сообщение assert_eq!<br>только тесты<br>Текст падения теста feed_refresh_enabled_only_for_default_pool_and_dedupes. |
| src.lossless.test.05 | нет данных | no data | lossless_gw.rs:1519 — тест-данные (Skip-причина в тесте)<br>только тесты<br>Повтор формулировки status.03 внутри теста failover_skips_cooled_endpoints. |

## 10. Core source modules — NetEase, Zvuk and Hitmoz — plus benchmarks

### rust/core/src/netease_gw.rs — источник каскада `netease` (ID: src.netease.*)

#### Пул шлюзов и перебор точек (`try_each`, breaker)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.netease.01 | шлюзы netease не заданы | NetEase gateways not configured | netease_gw.rs:209 (причина отказа)<br>lowercase, без ограничений<br>Пул `VGD_NETEASE_GATEWAYS` пуст — перебор шлюзов сразу возвращает ошибку |
| src.netease.02 | все шлюзы netease на кулдауне — позже попробую снова | all NetEase gateways are on cooldown — will retry later | netease_gw.rs:220 (причина отказа)<br>lowercase, без ограничений<br>Все экземпляры пула на кулдауне, попыток нет |
| src.netease.03 | ни один шлюз не ответил | none of the gateways responded | netease_gw.rs:222 (причина отказа)<br>lowercase, без ограничений<br>Финальный `Err` перебора: ни один шлюз не дал результата |
| src.netease.04 | публичный NetEase (gdstudio) недоступен — пропускаю источник | public NetEase (gdstudio) is unavailable — skipping this source | netease_gw.rs:305 (причина отказа)<br>lowercase, без ограничений<br>Breaker держит шлюз GD открытым после серии 503/429/таймаутов — мгновенный пропуск без сети |

#### GD Studio — основной бэкенд (gd_json и ниже)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.netease.05 | gdstudio ответил кодом {} | gdstudio returned {} | netease_gw.rs:410 (причина отказа)<br>lowercase, без ограничений<br>GD Studio вернул HTTP-код вне 2xx на поиск/поток/текст |
| src.netease.06 | gdstudio отдал html вместо json | gdstudio returned HTML instead of JSON | netease_gw.rs:414 (причина отказа)<br>lowercase, без ограничений<br>Тело ответа начинается с «<» — html-заглушка шлюза |
| src.netease.07 | не json: {e} | not json: {e} | netease_gw.rs:416, 672, 1123, 1154 (причина отказа)<br>lowercase, без ограничений<br>Тело не разбирается как JSON (ошибка serde; gd_json, fetch_json_public, fetch_json, fetch_json_cookie) |

#### Официальный API music.163.com (открытый поиск / резерв с cookie MUSIC_U)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.netease.08 | поиск NetEase: {last_err} | NetEase search: {last_err} | netease_gw.rs:632 (причина отказа)<br>lowercase, без ограничений<br>Основной запрос и все псевдонимы исполнителя кончились ошибкой поиска, кандидатов нет |
| src.netease.09 | music.163.com ответил кодом {} | music.163.com returned {} | netease_gw.rs:666, 1148 (причина отказа)<br>lowercase, без ограничений<br>Открытый JSON-поиск (fetch_json_public) или резерв с cookie (fetch_json_cookie) вернул не-2xx |
| src.netease.10 | music.163.com отдал html вместо json | music.163.com returned HTML instead of JSON | netease_gw.rs:670, 1152 (причина отказа)<br>lowercase, без ограничений<br>Ответ 163.com — html-страница вместо JSON |

#### Разбор ответов и ссылки потока

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.netease.11 | в массиве ответа нет ссылок | no links in response array | netease_gw.rs:992 (причина отказа)<br>lowercase, без ограничений<br>Обход массива записей song/url/v1 не дал ни одного url |
| src.netease.12 | в ответе нет ссылки на поток | no stream URL in response | netease_gw.rs:997 (причина отказа)<br>lowercase, без ограничений<br>Поля url/urls пусты или не начинаются с http |

#### Скачивание и проверка файла

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.netease.13 | шлюз отдал не звук и не json (mp3 или страница) | gateway returned neither FLAC nor JSON (MP3 or a web page) | netease_gw.rs:567–569 (причина отказа)<br>lowercase, без ограничений<br>Начало ответа шлюза — не `fLaC`, не `{`, не `[` (mp3 или html-страница) |
| src.netease.14 | скачанный файл не открылся | couldn't open downloaded file | netease_gw.rs:1059 (причина отказа)<br>lowercase, без ограничений<br>validate_file не смог открыть скачанный файл для проверки магии |
| src.netease.15 | шлюз отдал html-страницу вместо звука | gateway returned an HTML page instead of audio | netease_gw.rs:1076–1078 (причина отказа)<br>lowercase, без ограничений<br>Файл начинается с `<!`/`<h`/`<HT` — посадочная страница шлюза или Cloudflare |
| src.netease.16 | это не FLAC (магии fLaC нет) | not FLAC (missing fLaC signature) | netease_gw.rs:1080 (причина отказа)<br>lowercase, без ограничений<br>Проверка магии `fLaC` не прошла (mp3/mp4/мусор); частичный файл удаляется |

#### HTTP-статусы и коды шлюза (classify_status, fetch_json)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.netease.17 | код {c} | code {c} | netease_gw.rs:457 (как {code}), 1092 (как {c}) (причина отказа)<br>lowercase, без ограничений<br>Скачивание файла потока GD вернуло код вне 2xx (457); прочие коды в classify_status (1092) |
| src.netease.18 | шлюз отказал ({code}) | gateway rejected the request ({code}) | netease_gw.rs:1089 (причина отказа, кулдаун)<br>lowercase, без ограничений<br>HTTP 403/429 — шлюз кладётся на кулдаун, запрос идёт к следующему |
| src.netease.19 | ошибка шлюза ({c}) | gateway error ({c}) | netease_gw.rs:1090 (причина отказа, кулдаун)<br>lowercase, без ограничений<br>HTTP 5xx — шлюз болен |
| src.netease.20 | нет данных ({code}) | no data ({code}) | netease_gw.rs:1091 (причина отказа)<br>lowercase, без ограничений<br>HTTP 404/410 — переход к следующему шлюзу без кулдауна |
| src.netease.21 | html вместо json у {host} | HTML instead of JSON from {host} | netease_gw.rs:1117–1120 (причина отказа)<br>lowercase, без ограничений<br>HTTP 200, но тело — html (посадочная страница шлюза/Cloudflare); кулдаун не ставится |
| src.netease.22 | ошибка шлюза (code {c}) | gateway error (code {c}) | netease_gw.rs:1128 (причина отказа, кулдаун)<br>lowercase, без ограничений<br>При HTTP 200 поле `code` ответа NCMA/Music.163 = 5xx |
| src.netease.23 | отказ шлюза (code {c}) | gateway rejected the request (code {c}) | netease_gw.rs:1130 (причина отказа)<br>lowercase, без ограничений<br>При HTTP 200 поле `code` = прочие коды (400/401/…) |
| src.netease.24 | нет адресов запроса | no request endpoints | netease_gw.rs:1159 (причина отказа)<br>lowercase, без ограничений<br>fetch_json_any вызван с пустым списком вариантов адреса |

#### Текст песни (запасной .lrc)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.netease.25 | в ответе нет текста | no lyrics in the response | netease_gw.rs:1268 (причина отказа)<br>lowercase, без ограничений<br>Ответ lyric-эндпоинта шлюза не содержит текста песни; перебор идёт к следующему шлюзу |

### rust/core/src/zvuk_dl.rs — источник каскада `zvuk` (ID: src.zvuk.*)

#### REST и GraphQL: ошибки запросов

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.zvuk.01 | «Звук» ответил кодом {} | «Zvuk» returned {} | zvuk_dl.rs:115 (причина отказа)<br>lowercase, без ограничений<br>REST `api/tiny` вернул HTTP-код вне 2xx |
| src.zvuk.02 | «Звук» отдал html вместо json (проверьте токен) | «Zvuk» returned HTML instead of JSON (check your token) | zvuk_dl.rs:119, 140 (причина отказа)<br>lowercase, без ограничений<br>REST/GraphQL отдал html вместо JSON — обычно признак неверного токена |
| src.zvuk.03 | не json: {e} | not json: {e} | zvuk_dl.rs:121, 143 (причина отказа)<br>lowercase, без ограничений<br>Тело ответа не разбирается как JSON (tiny_get, gql) |
| src.zvuk.04 | каталог «Звука» ответил кодом {} | «Zvuk» catalog returned {} | zvuk_dl.rs:136 (причина отказа)<br>lowercase, без ограничений<br>GraphQL-эндпоинт каталога вернул не-2xx |
| src.zvuk.05 | неизвестная ошибка | unknown error | zvuk_dl.rs:149 (подпись)<br>lowercase, без ограничений<br>Fallback-текст, если GraphQL прислал errors без поля message |
| src.zvuk.06 | каталог «Звука»: {first} | «Zvuk» catalog: {first} | zvuk_dl.rs:150 (причина отказа)<br>lowercase, без ограничений<br>Текст первой ошибки GraphQL (errors[0].message) |

#### Разворачивание ссылки и запасная HTML-страница

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.zvuk.07 | Звук: API не отдал треки — беру названия со страницы. | Zvuk: API returned no tracks — reading titles from the page. | zvuk_dl.rs:364 (лог)<br>lowercase, без ограничений<br>API ответил без треков — переход к разбору HTML-страницы браузера |
| src.zvuk.08 | Звук: {e} — беру названия со страницы. | Zvuk: {e} — reading titles from the page. | zvuk_dl.rs:365 (лог)<br>lowercase, без ограничений<br>Ошибка API (gql/tiny_get) — переход к HTML-странице |
| src.zvuk.09 | Звук: страница тоже недоступна: {e} | Zvuk: page is unavailable too: {e} | zvuk_dl.rs:378 (причина отказа)<br>lowercase, без ограничений<br>Запасная HTML-страница тоже не скачалась — источник падает |
| src.zvuk.10 | Звук: в API и на странице треков нет (id {id}) — вставьте названия треков списком | Zvuk: no tracks from the API or page (id {id}) — paste a list of track names | zvuk_dl.rs:382–384 (причина отказа)<br>lowercase, без ограничений<br>API и страница не дали ни одного трека; подсказка пользователю |
| src.zvuk.11 | Звук | Zvuk | zvuk_dl.rs:386, 401, 409, 426–427, 497 (подпись)<br>подпись службы; регистр как есть<br>Имя списка по умолчанию (страница/релиз/плейлист без названия) и название службы в MusicList |

#### Поиск замены (ISRC → «исполнитель + название»)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.zvuk.12 | Звук: быстрый поиск не удался — {e} | Zvuk: quick search failed — {e} | zvuk_dl.rs:653 (лог)<br>lowercase, без ограничений<br>quickSearch упал — идёт полный поиск каталога |
| src.zvuk.13 | Звук: поиск каталога не удался — {e} | Zvuk: catalog search failed — {e} | zvuk_dl.rs:666 (лог)<br>lowercase, без ограничений<br>Полный поиск тоже упал; кандидатов нет |
| src.zvuk.14 | Звук: в каталоге похожего трека нет. | Zvuk: no match in the catalog. | zvuk_dl.rs:944 (лог)<br>lowercase, без ограничений<br>Ни совпадения по ISRC, ни текстового совпадения с допуском ±2 с — Ok(false) |
| src.zvuk.15 | Звук: нашёл «{} — {}» (id {}). | Zvuk: found «{} — {}» (id {}). | zvuk_dl.rs:947–950 (лог)<br>lowercase, без ограничений<br>Найден кандидат замены; подставляются исполнитель, название, id |

#### Поток и скачанный файл

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.zvuk.16 | Звук: ссылку на поток не получили ({err}) | Zvuk: couldn't get the stream URL ({err}) | zvuk_dl.rs:778 (причина отказа)<br>lowercase, без ограничений<br>Оба варианта `track/stream` (flac и обычный) не дали ссылки |
| src.zvuk.17 | FLAC лежит в MP4-обёртке — нужна распаковка ffmpeg | FLAC in an MP4 container — extract it with ffmpeg | zvuk_dl.rs:842 (причина отказа)<br>lowercase, без ограничений<br>Сниффер: `ftyp` вместо `fLaC`; файл сохраняется для распаковки |
| src.zvuk.18 | это не FLAC (магии fLaC нет) — «Звук» отдал lossy или страницу ошибки | not FLAC (missing fLaC signature) — «Zvuk» returned lossy audio or an error page | zvuk_dl.rs:845, 861 (причина отказа)<br>lowercase, без ограничений<br>Не FLAC и не MP4 (mp3/html/мусор) — файл удаляется (validate_file, prepare_downloaded) |
| src.zvuk.19 | не запустился ffmpeg: {e} | couldn't start ffmpeg: {e} | zvuk_dl.rs:875 (причина отказа)<br>lowercase, без ограничений<br>Не удалось стартовать процесс ffmpeg для распаковки MP4-обёртки |
| src.zvuk.20 | ffmpeg не смог распаковать FLAC из MP4-обёртки | ffmpeg couldn't extract FLAC from the MP4 container | zvuk_dl.rs:879 (причина отказа)<br>lowercase, без ограничений<br>ffmpeg завершился с ошибкой; временный и исходный файлы удаляются |
| src.zvuk.21 | не заменить файл: {e} | couldn't replace file: {e} | zvuk_dl.rs:881 (причина отказа)<br>lowercase, без ограничений<br>Копирование распакованного FLAC поверх исходного не удалось |
| src.zvuk.22 | Звук: качаю поток трека {track_id}… | Zvuk: downloading track stream {track_id}… | zvuk_dl.rs:897 (лог)<br>lowercase, без ограничений<br>Начало скачивания потока трека |
| src.zvuk.23 | поток ответил кодом {code} | stream request returned {code} | zvuk_dl.rs:905 (причина отказа)<br>lowercase, без ограничений<br>CDN-поток вернул HTTP-код вне 2xx |
| src.zvuk.24 | сеть: {e} | network: {e} | zvuk_dl.rs:913 (причина отказа)<br>lowercase, без ограничений<br>Сетевая ошибка при скачивании потока — попытка прерывается |

### rust/core/src/hitmoz_dl.rs — lossy-источник каскада `hitmoz` (ID: src.hitmoz.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| src.hitmoz.01 | зеркал Hitmoz нет | no Hitmoz mirrors | hitmoz_dl.rs:395 (причина отказа)<br>lowercase, без ограничений<br>Стартовый текст последней ошибки поиска: список зеркал пуст, перебирать нечего |
| src.hitmoz.02 | hitmoz: файл слишком мал — превью или ошибка сайта | Hitmoz: file too small — preview or site error | hitmoz_dl.rs:468 (причина отказа)<br>lowercase, без ограничений<br>Скачанный файл < 10 КиБ — превью/заглушка, файл удаляется |
| src.hitmoz.03 | hitmoz: отдали не MP3 (скорее всего HTML) | Hitmoz: not MP3 (probably HTML) | hitmoz_dl.rs:480 (причина отказа)<br>lowercase, без ограничений<br>Магия MP3 (ID3/синхрофрейм) не найдена — html-заглушка, файл удаляется |
| src.hitmoz.04 | hitmoz: короткое превью ({:.0} с вместо целого трека) | Hitmoz: short preview ({:.0} s instead of the full track) | hitmoz_dl.rs:490–493 (причина отказа)<br>lowercase, без ограничений<br>Проба ffmpeg: длительность < 45 с при ожидаемой > 60 с — нарезка-превью, файл удаляется |

### rust/core/src/bench.rs — CLI dev-утилита бенчмарка `vgd bench` (ID: bench.*)

#### CLI-аргументы, запуск и запись артефактов

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| bench.01 | --format: ожидается flac или as-is, а не «{other}» | --format: expected flac or as-is, not «{other}» | bench.rs:48–51 (CLI-справка/ошибка)<br>CLI dev-утилита; регистр оригинала<br>Неверное значение аргумента `--format` |
| bench.02 | неизвестный источник «{k}»; доступные: {} | unknown source «{k}»; available: {} | bench.rs:479–487 (CLI-справка/ошибка)<br>CLI dev-утилита; регистр оригинала<br>`--sources` содержит ключ вне `accounts::SOURCES`; перечисляются доступные |
| bench.03 | --sources: список источников пуст | --sources: empty source list | bench.rs:493 (CLI-справка/ошибка)<br>CLI dev-утилита; регистр оригинала<br>`--sources` задан, но валидных ключей нет |
| bench.04 | --out: {e} | --out: {e} | bench.rs:1280 (CLI-ошибка)<br>CLI dev-утилита; регистр оригинала<br>Не удалось создать папку артефактов `--out` |
| bench.05 | в списке нет треков | no tracks in the list | bench.rs:1278 (CLI-ошибка)<br>CLI dev-утилита; регистр оригинала<br>Прогон запущен с пустым списком треков |
| bench.06 | bench_raw.jsonl: {e} | bench_raw.jsonl: {e} | bench.rs:1317 (CLI-ошибка)<br>CLI dev-утилита; регистр оригинала<br>Не удалось открыть/создать файл сырых записей на дописывание |
| bench.07 | bench_summary.md: {e} | bench_summary.md: {e} | bench.rs:1189 (CLI-ошибка)<br>CLI dev-утилита; регистр оригинала<br>Не удалось записать markdown-сводку |
| bench.08 | bench_summary.json: {e} | bench_summary.json: {e} | bench.rs:1191, 1193 (CLI-ошибка)<br>CLI dev-утилита; регистр оригинала<br>Сериализация или запись JSON-сводки не удалась |

#### Причины неактивности источников (inactive_unconfigured)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| bench.09 | не выполнен вход VK или поиск VK выключен | not signed in to VK or VK search is off | bench.rs:455 (причина отказа/статус)<br>CLI dev-утилита; lowercase, без ограничений<br>Источник vk неактивен: нет входа или поиск выключен (пишется в fail_reason и в лог) |
| bench.10 | не выполнен вход Яндекс Музыки или источник выключен | not signed in to Yandex Music or source is off | bench.rs:456 (причина отказа/статус)<br>CLI dev-утилита; lowercase, без ограничений<br>Источник yandex неактивен |
| bench.11 | нет токена «Звука» (zvuk_token) | no «Zvuk» token (zvuk_token) | bench.rs:457 (причина отказа/статус)<br>CLI dev-утилита; lowercase, без ограничений<br>Источник zvuk неактивен: настройка пуста |
| bench.12 | проверка Cloudflare не пройдена (state != ready) | Cloudflare check incomplete (state != ready) | bench.rs:458 (причина отказа/статус)<br>CLI dev-утилита; lowercase, без ограничений<br>Источник khinsider неактивен: state не готов |
| bench.13 | нет входа Soulseek (username/password) | not signed in to Soulseek (username/password) | bench.rs:461 (причина отказа/статус)<br>CLI dev-утилита; lowercase, без ограничений<br>Сборка с P2P, но учётные данные soulseek пусты |
| bench.14 | P2P нет в этой сборке | P2P unavailable in this build | bench.rs:463, 466 (причина отказа/статус)<br>CLI dev-утилита; lowercase, без ограничений<br>Источники soulseek/trackers неактивны: сборка без фичи `p2p` |
| bench.15 | источник недоступен в этой конфигурации | source unavailable in this configuration | bench.rs:469 (причина отказа/статус)<br>CLI dev-утилита; lowercase, без ограничений<br>Прочие ключи источников вне перечисленных случаев |

#### Классификация исходов попытки (classify_error)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| bench.16 | нет прямого скачивания | no direct download | bench.rs:1204 (маркер-подстрока)<br>маркер-подстрока для классификации<br>Вместе с `PAID_SKIP_REASON` bandcamp и `paid` даёт исход `skipped_paid` |
| bench.17 | не совпал с оригиналом | didn't match the original | bench.rs:1209 (маркер-подстрока)<br>маркер-подстрока для классификации<br>Исход `rejected_wrong_audio_fp` |
| bench.18 | звук не совпал | audio didn't match | bench.rs:1209 (маркер-подстрока)<br>маркер-подстрока для классификации<br>Исход `rejected_wrong_audio_fp` |
| bench.19 | лимит | limit | bench.rs:1216 (маркер-подстрока)<br>маркер-подстрока для классификации<br>Вместе с `429`/`too many`/`rate` даёт исход `rate_limited_cooldown` |
| bench.20 | слишком много запросов | too many requests | bench.rs:1217 (маркер-подстрока)<br>маркер-подстрока для классификации<br>Исход `rate_limited_cooldown` |
| bench.21 | сеть: | network: | bench.rs:1222 (маркер-подстрока)<br>маркер-подстрока для классификации<br>Префикс сетевых ошибок; исход `net_error` |

#### Журнал прогона

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| bench.22 | [bench] {key}: inactive_unconfigured — {} | [bench] {key}: inactive_unconfigured — {} | bench.rs:1336–1339 (лог; русской графики нет — только тире)<br>CLI dev-утилита; lowercase, без ограничений<br>Служебная запись неактивного источника: ключ и причина из inactive_reason |
| bench.23 | [bench] baseline RTT {key} ({}): {} мс | [bench] baseline RTT {key} ({}): {} ms | bench.rs:1347–1351 (лог)<br>CLI dev-утилита; lowercase, без ограничений<br>Замер базовой сетевой задержки источника (3 TCP-подключения, медиана); без данных — тире |
| bench.24 | pending не пуст | pending isn't empty | bench.rs:1422 (panic-сообщение expect)<br>CLI dev-утилита; dev-текст<br>Защитное утверждение планировщика попыток; наружу только при панике |
| bench.25 | flac пережат из lossy (спектр) | fake lossless upscaled from lossy (spectrum check) | bench.rs:1495 (fail_reason записи)<br>CLI dev-утилита; lowercase, без ограничений<br>Антифейк забраковал спектр lossless-файла — исход `rejected_fake_spectrum` |
| bench.26 | звук не совпал с оригиналом (сходство {:.0}%) | audio didn't match the original (similarity {:.0}%) | bench.rs:1498–1501 (fail_reason записи)<br>CLI dev-утилита; lowercase, без ограничений<br>Отпечаток кандидата ниже порога SAME_MIN — исход `rejected_wrong_audio_fp` |
| bench.27 | [Трек {track_idx}/{total_tracks}: {}] {}{eta_part} | [track {track_idx}/{total_tracks}: {}] {}{eta_part} | bench.rs:1563–1567 (лог)<br>CLI dev-утилита; lowercase, без ограничений<br>Живой прогресс по треку: номер/всего, трек, заметки по источникам и ETA |

#### Сводка bench_summary.md: шапка, baseline, неактивные (человекочитаемый отчёт)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| bench.28 | # Бенчмарк источников Very Good Downloader | # Very Good Downloader source benchmark | bench.rs:999 (заголовок отчёта)<br>CLI dev-утилита; заголовок .md-отчёта<br>Первая строка bench_summary.md |
| bench.29 | - Список: `{}`\n- Режим запроса: **{}**\n- Треков в прогоне: {}\n- Записей: {}\n\n | - List: `{}`\n- Requested format: **{}**\n- Tracks tested: {}\n- Records: {}\n\n | bench.rs:1000–1006 (шапка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Список-источник, режим запроса (flac/as-is), число треков и записей |
| bench.30 | ## Базовая задержка сети (baseline RTT, медиана 3 TCP-подключений)\n\n | ## Baseline network latency (baseline RTT, median of 3 TCP connections)\n\n | bench.rs:1010 (заголовок раздела)<br>CLI dev-утилита; заголовок .md-отчёта<br>Раздел замеров RTT по источникам |
| bench.31 | \| Источник \| Хост \| RTT (мс) \|\n\|---\|---\|---\|\n | \| Source \| Host \| RTT (ms) \|\n\|---\|---\|---\|\n | bench.rs:1011 (шапка таблицы отчёта)<br>CLI dev-утилита; шапка таблицы<br>Таблица «источник → хост → RTT»; для источников без замера пишется тире |
| bench.32 | — | — | bench.rs:971, 992, 1019, 1074, 1350 (подпись-заглушка)<br>CLI dev-утилита; символ-заглушка<br>Тире вместо пустого значения в таблицах сводки и в логе baseline (fmt_num, fmt_ms, median_download_mbps, RTT) |
| bench.33 | - **{}** — {}\n | - **{}** — {}\n | bench.rs:1031 (строка отчёта; только тире)<br>CLI dev-утилита; строка списка<br>Пункт раздела неактивных: «источник — причина» |
| bench.34 | ## Неактивные источники (inactive_unconfigured, по одному разу)\n\n | ## Inactive sources (inactive_unconfigured, listed once)\n\n | bench.rs:1028 (заголовок раздела)<br>CLI dev-утилита; заголовок .md-отчёта<br>Раздел служебных записей неактивных источников |
| bench.35 | ## 1. Эффективность источников\n\n | ## 1. Source performance\n\n | bench.rs:1040 (заголовок раздела)<br>CLI dev-утилита; заголовок .md-отчёта<br>Основная таблица по источникам |
| bench.36 | \| Источник \| Находок (Hit %) \| Честный Lossless (%) \| Реальный Hi-Res 24-bit (%) \| Фейки спектра / Padding (%) \| Промах звука FP (%) \| Медиана Search − RTT (мс) \| Медиана Download (МБ/с) \| Полное время p50 (мс) \| p90 (мс) \| Ошибки сети/503 (%) \|\n | \| Source \| Matches (Hit %) \| Genuine lossless (%) \| Genuine 24-bit Hi-Res (%) \| Spectrum rejects / padding (%) \| Audio fingerprint mismatches (%) \| Median search − RTT (ms) \| Median download (MB/s) \| Total time p50 (ms) \| p90 (ms) \| Network errors/503s (%) \|\n | bench.rs:1041 (шапка таблицы отчёта)<br>CLI dev-утилита; шапка таблицы<br>Колонки таблицы эффективности |
| bench.37 | \nЗнаменатели: Hit/Lossless/Hi-Res/сеть — от числа попыток источника; фейки/Padding и FP — от числа скачанных файлов.\n\n | \nDenominators: Hits/lossless/Hi-Res/network errors — all attempts for that source; fakes/padding and fingerprint mismatches — downloaded files only.\n\n | bench.rs:1081 (примечание отчёта)<br>CLI dev-утилита; регистр оригинала<br>Пояснение знаменателей процентов после таблицы |

#### Сводка: стоимость этапов постобработки на CPU

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| bench.38 | ## 2. Стоимость этапов постобработки на CPU (p50 / p90 / max, мс)\n\n | ## 2. CPU time by post-processing phase (p50 / p90 / max, ms)\n\n | bench.rs:1084 (заголовок раздела)<br>CLI dev-утилита; заголовок .md-отчёта<br>Раздел CPU-фаз |
| bench.39 | ### Построение эталона ReferenceCache (один раз на трек)\n\n | ### Building the ReferenceCache (once per track)\n\n | bench.rs:1087 (заголовок подраздела)<br>CLI dev-утилита; заголовок .md-отчёта<br>Таблица построения эталона отпечатка (справочно, в активные фазы не входит) |
| bench.40 | \| Тип эталона \| Треков \| p50 \| p90 \| max \|\n\|---\|---:\|---:\|---:\|---:\|\n | \| Reference type \| Tracks \| p50 \| p90 \| max \|\n\|---\|---:\|---:\|---:\|---:\|\n | bench.rs:1088 (шапка таблицы отчёта)<br>CLI dev-утилита; шапка таблицы<br>Шапка таблицы эталонов |
| bench.41 | \| Фаза \| p50 \| p90 \| max \|\n\|---\|---:\|---:\|---:\|\n | \| Phase \| p50 \| p90 \| max \|\n\|---\|---:\|---:\|---:\|\n | bench.rs:1102 (шапка таблицы отчёта)<br>CLI dev-утилита; шапка таблицы<br>Шапка таблицы CPU-фаз |
| bench.42 | Спектральная анти-фейк проверка | Spectrum check | bench.rs:1104 (название фазы в таблице)<br>CLI dev-утилита; регистр оригинала<br>Строка фазы anti_fake |
| bench.43 | Сверка отпечатка кандидата | Verify candidate fingerprint | bench.rs:1105 (название фазы в таблице)<br>CLI dev-утилита; регистр оригинала<br>Строка фазы fingerprint |
| bench.44 | Перекодирование/ремукс ffmpeg | ffmpeg encode/remux | bench.rs:1106 (название фазы в таблице)<br>CLI dev-утилита; регистр оригинала<br>Строка фазы remux_encode |
| bench.45 | Вшивание тегов и .lrc | Embed tags and .lrc | bench.rs:1107 (название фазы в таблице)<br>CLI dev-утилита; регистр оригинала<br>Строка фазы tagging |
| bench.46 | \nДоля CPU-постобработки от активного времени скачанных файлов: **{:.1}%** (сеть и поиск — остальное).\n\n | \nCPU post-processing share of active time for downloaded files: **{:.1}%** (the rest is network and search time — combined).\n\n | bench.rs:1118–1121 (итог раздела)<br>CLI dev-утилита; регистр оригинала<br>Доля CPU-фаз от суммарного активного времени |

#### Сводка: эксклюзивность и пересечения

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| bench.47 | ## 3. Эксклюзивность и пересечения (Exclusivity & Tournament)\n\n | ## 3. Exclusivity and overlap (Exclusivity & Tournament)\n\n | bench.rs:1124 (заголовок раздела)<br>CLI dev-утилита; заголовок .md-отчёта<br>Раздел пересечений источников |
| bench.48 | - Треков, найденных хотя бы где-то честно: **{}** из {}\n- Треков, где источники отдали разное качество (разные битность/частота): **{}** — турнирный режим Hi-Res здесь окупается.\n | - Tracks with a genuine match, on at least one source: **{}** of {}\n- Tracks where quality varied, depending on the source (bit depth/sample rate): **{}** — the Hi-Res shootout pays off here.\n | bench.rs:1125–1130 (строки отчёта)<br>CLI dev-утилита; регистр оригинала<br>Две сводки: покрытие треков и расхождение качества между источниками |
| bench.49 | \nТреки, найденные ТОЛЬКО на одном источнике:\n\n | \nExclusive tracks, found on just one source:\n\n | bench.rs:1133 (подзаголовок отчёта)<br>CLI dev-утилита; регистр оригинала<br>Вводка к таблице эксклюзивных находок |
| bench.50 | \| Источник \| Эксклюзивных треков \|\n\|---\|---:\|\n | \| Source \| Exclusive tracks \|\n\|---\|---:\|\n | bench.rs:1134 (шапка таблицы отчёта)<br>CLI dev-утилита; шапка таблицы<br>Таблица «источник → число эксклюзивных треков» |

#### Сводка: рекомендации по каскаду и методология

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| bench.51 | ## 4. Рекомендации по каскаду (по цифрам прогона)\n\n | ## 4. Source order recommendations (based on this run)\n\n | bench.rs:1155 (заголовок раздела)<br>CLI dev-утилита; заголовок .md-отчёта<br>Раздел рекомендаций по порядку источников |
| bench.52 | - **Пресет «Высокий» (`music_order`)** — сортировка по `AuthenticHitRate / p50_active_sec`:\n\n  `{}`\n | - **«high» preset (`music_order`)** — ranked by `AuthenticHitRate / p50_active_sec`:\n\n  `{}`\n | bench.rs:1156–1159 (строка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Рекомендуемый порядок источников по скорингу; списки соединяются « → » |
| bench.53 | - **Пресет «Средний»** (преимущественно lossy-источники с ненулевым hit, до 6):\n\n  `{}`\n | - **«medium» preset** (mostly lossy sources with at least one hit, up to 6):\n\n  `{}`\n | bench.rs:1160–1163 (строка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Рекомендуемый средний пул источников |
| bench.54 | - **Пресет «Hi-Res»**: настоящего честного 24-bit ≥88,2 кГц в прогоне не встретилось — пул собран из lossless-источников по скорингу:\n\n | - **«Hi-Res» preset**: No genuine 24-bit audio at ≥88,2 kHz in this run — lossless sources ranked by score:\n\n | bench.rs:1168 (строка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Fallback-вариант пресета Hi-Res, если реального Hi-Res нет |
| bench.55 | - **Пресет «Hi-Res»** (источники с честным 24-bit ≥88,2 кГц, по доле таких находок):\n\n | - **«Hi-Res» preset** (sources with genuine 24-bit audio at ≥88,2 kHz, ranked by share of those hits):\n\n | bench.rs:1170 (строка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Обычный вариант пресета Hi-Res |
| bench.56 | ## Методология\n\n | ## Methodology\n\n | bench.rs:1174 (заголовок раздела)<br>CLI dev-утилита; заголовок .md-отчёта<br>Заключительный раздел отчёта |
| bench.57 | - Каждый источник гоняется отдельно и до конца (без каскадного раннего выхода); yt-dlp-источники — первый скачавшийся кандидат, прямые — штатный `music_*_track`.\n | - Each source runs independently to completion (no early exit from the cascade); yt-dlp sources — first successful download, direct sources — standard `music_*_track`.\n | bench.rs:1175 (методика, строка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Пункт методики: изоляция источников |
| bench.58 | - Граница «поиск/скачивание» у прямых источников — первый байт файла на диске (поллинг каталога попытки, ~5 мс); у yt-dlp — реальные вызовы поиска/info и скачивания.\n | - The «search/download» boundary for direct sources — the first byte written to disk (attempt directory polled, interval ~5 ms); for yt-dlp — the actual search/info and download calls.\n | bench.rs:1176 (методика, строка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Пункт методики: разделение фаз |
| bench.59 | - `t_throttle_wait_ms` (ожидание локального рейт-лимитера) и базовый RTT в активные фазы не входят; `t_search_net_adjusted_ms = max(0, t_search − RTT)`.\n | - `t_throttle_wait_ms` (time waiting on the local rate limiter) and baseline RTT aren't counted in active phases; `t_search_net_adjusted_ms = max(0, t_search − RTT)`.\n | bench.rs:1177 (методика, строка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Пункт методики: исключение ожидания и RTT (в формуле знак − U+2212) |
| bench.60 | - Эффективная разрядность — по младшим битам s32le-декода середины трека; апсэмпл Hi-Res — по энергии выше 23 кГц.\n | - Effective bit depth — from the low bits of s32le audio decoded mid-track; upsampled Hi-Res — detected by checking for energy above 23 kHz.\n | bench.rs:1178 (методика, строка отчёта)<br>CLI dev-утилита; регистр оригинала<br>Пункт методики: детекторы фейкового 24-bit и апсэмпла |

## 11. Core P2P — Soulseek, BitTorrent, trackers and CUE

### rust/core/src/p2p/soulseek.rs (ID: p2p.slsk.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| p2p.slsk.01 | укажите логин и пароль Soulseek в настройках музыки | enter your Soulseek username and password in music settings | soulseek.rs:152 — причина отказа<br>lowercase, без ограничений<br>Создание провайдера: не задан логин или пароль Soulseek в настройках музыки; P2pError::Configuration, движок работает только с magnet |
| p2p.slsk.02 | Soulseek: соединения через SOCKS5 (по ролям) | Soulseek: connections via SOCKS5 (by role) | soulseek.rs:178 — лог<br>lowercase, без ограничений<br>info-лог при сборке клиента: какие TCP-роли Soulseek (server/peer/transfer/distributed) идут через SOCKS5 согласно режиму прокси; host/port в полях лога |
| p2p.slsk.03 | Soulseek: прямой вход не удался — пробую через прокси сервера | Soulseek: direct sign-in failed — trying the server proxy | soulseek.rs:238 — лог<br>lowercase, без ограничений<br>info-лог фоллбэка: прямой вход на сервер не удался за 4 с (DIRECT_CONNECT_TIMEOUT) — клиент пересобирается с server-прокси SOCKS5 |
| p2p.slsk.04 | Soulseek connected (через прокси сервера) | Soulseek connected (via server proxy) | soulseek.rs:248 — лог<br>lowercase, без ограничений<br>info-лог: вход на сервер Soulseek удался через SOCKS5-прокси после неудачного прямого |
| p2p.slsk.05 | Soulseek: не удалось подключиться | Soulseek: couldn't connect | soulseek.rs:274, 283 — причина отказа<br>lowercase, без ограничений<br>Ошибка подключения к серверу Soulseek (контекст map_client_error); после двоеточия дописывается текст ошибки soulseek-client |
| p2p.slsk.06 | Soulseek: сервер не ответил за {} с | Soulseek: server didn't respond within {} s | soulseek.rs:277 — причина отказа<br>lowercase, без ограничений<br>P2pError::Timeout: сервер не ответил за N секунд (потолок прямого/прокси входа); `{}` — число секунд |
| p2p.slsk.07 | Soulseek: загрузка не удалась | Soulseek: download failed | soulseek.rs:399, 412, 1237 — причина отказа<br>lowercase, без ограничений<br>Ошибка старта (399) или завершения (412, 1237) передачи файла у пира; после двоеточия текст ошибки soulseek-client |
| p2p.slsk.08 | Soulseek: пир отдаёт слишком медленно | Soulseek: peer transfer is too slow | soulseek.rs:415 — причина отказа<br>lowercase, без ограничений<br>Watchdog скорости: активный пир качает со средней скоростью ниже 50 КБ/с или байты не растут 6 с — попытка отменяется, движок берёт следующего кандидата |
| p2p.slsk.09 | Soulseek: передача завершилась: {} | Soulseek: transfer ended: {} | soulseek.rs:422 — причина отказа<br>lowercase, без ограничений<br>Передача завершилась не успехом (пир отменил, ошибка состояния); `{}` — состояние из soulseek-client (латиницей) |
| p2p.slsk.10 | не Soulseek-источник | not a Soulseek source | soulseek.rs:440, 704, 735 — причина отказа<br>lowercase, без ограничений<br>В стрим (440), resolve (704) или download (735) передан locator другого протокола — неверный тип источника |
| p2p.slsk.11 | Soulseek: загрузка префикса не удалась | Soulseek: couldn't download the start of the file | soulseek.rs:586 — причина отказа<br>lowercase, без ограничений<br>Стрим: фоновая докачка префикса файла упала (writer сообщил о сбое) — URL в ffmpeg не отдаётся |
| p2p.slsk.12 | Soulseek: файл не имеет ожидаемой lossless-сигнатуры | Soulseek: file is missing the expected lossless signature | soulseek.rs:603, 763 — причина отказа<br>lowercase, без ограничений<br>Файл от пира начинается не с fLaC/RIFF (например, апконверт из lossy): в стриме префикс отбраковывается (603), при скачивании файл удаляется (763) |
| p2p.slsk.13 | Soulseek: получено {actual} из {size} байт | Soulseek: received {actual} of {size} bytes | soulseek.rs:752 — причина отказа<br>lowercase, без ограничений<br>После загрузки размер кэш-файла не совпал с заявленным пиром; файл удаляется, кандидат считается неудачным |

### rust/core/src/p2p/torrent.rs (ID: p2p.torrent.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| p2p.torrent.01 | BitTorrent: пирские соединения через SOCKS5 | BitTorrent: peer connections via SOCKS5 | torrent.rs:112 — лог<br>lowercase, без ограничений<br>info-лог: в режиме «весь трафик» пирские соединения BitTorrent идут через SOCKS5; host/port в полях лога |
| p2p.torrent.02 | librqbit: не запустилась сессия: {e:#} | librqbit: couldn't start session: {e:#} | torrent.rs:117 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: librqbit-сессия не стартовала (каталог/конфиг) — источник BitTorrent недоступен |
| p2p.torrent.03 | .torrent скачан по HTTPS | .torrent downloaded over HTTPS | torrent.rs:155 — лог<br>lowercase, без ограничений<br>debug-лог: .torrent-файл раздачи (Nyaa/Torznab) получен по HTTPS — метаданные мгновенно, без BEP-9; url/bytes в полях лога |
| p2p.torrent.04 | не удалось скачать .torrent, фоллбэк на magnet | couldn't download .torrent, falling back to magnet | torrent.rs:159 — лог<br>lowercase, без ограничений<br>warn-лог: HTTPS-скачивание .torrent не удалось — раздача добавляется по magnet как раньше; url/error в полях лога |
| p2p.torrent.05 | librqbit: magnet не разрешился: {e:#} | librqbit: couldn't resolve magnet link: {e:#} | torrent.rs:170 — причина отказа<br>lowercase, без ограничений<br>P2pError::Network: magnet не разрешился в метаданные (add_torrent вернул ошибку) |
| p2p.torrent.06 | librqbit: неожиданный list-only ответ | librqbit: unexpected list-only response | torrent.rs:179 — причина отказа<br>lowercase, без ограничений<br>P2pError::Other: librqbit вернул ListOnly вместо handle раздачи — неожиданное состояние API |
| p2p.torrent.07 | раздача добавлена, метаданные готовы | torrent added, metadata ready | torrent.rs:189 — лог<br>lowercase, без ограничений<br>debug-лог: раздача добавлена и инициализирована, метаданные (число файлов) получены; hash/files в полях лога |
| p2p.torrent.08 | librqbit: инициализация раздачи: {e:#} | librqbit: torrent setup: {e:#} | torrent.rs:195 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: раздача добавлена, но не инициализировалась (метаданные не получены/ошибка librqbit) |
| p2p.torrent.09 | метаданные раздачи ещё не получены | torrent metadata not available yet | torrent.rs:225 — причина отказа<br>lowercase, без ограничений<br>P2pError::NotFound: запрошен список файлов, но метаданные раздачи ещё не скачались |
| p2p.torrent.10 | в раздаче нет FLAC-файлов | torrent has no FLAC files | torrent.rs:252 — причина отказа<br>lowercase, без ограничений<br>P2pError::NotFound: среди файлов раздачи нет ни одного FLAC (flac_files) |
| p2p.torrent.11 | не BitTorrent-источник | not a BitTorrent source | torrent.rs:272 — причина отказа<br>lowercase, без ограничений<br>P2pError::InvalidInput: в select_file передан locator другого протокола |
| p2p.torrent.12 | файл {file_index} не {} или не существует; индексы: {available} | file {file_index} isn't {} or doesn't exist; indexes: {available} | torrent.rs:298 — причина отказа<br>lowercase, без ограничений<br>P2pError::NotFound: файла с выбранным индексом нет или он не нужного расширения; `{}` — список расширений (flac/wv/ape/wav/cue), `{available}` — доступные индексы через запятую |
| p2p.torrent.13 | файл {} слишком велик для CUE-листа ({} байт) | file {} is too large for a CUE sheet ({} bytes) | torrent.rs:360 — причина отказа<br>lowercase, без ограничений<br>P2pError::InvalidInput: CUE-файл в раздаче больше 4 МиБ (MAX_CUE_BYTES) и не читается как лист; `{}` — путь файла, второй `{}` — размер |
| p2p.torrent.14 | librqbit: открыть поток: {e:#} | librqbit: opening stream: {e:#} | torrent.rs:373, 457 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: не удалось открыть поток файла librqbit (докачка CUE 373, докачка выбранного FLAC 457) |
| p2p.torrent.15 | librqbit: продолжение раздачи: {e:#} | librqbit: resuming torrent: {e:#} | torrent.rs:395 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: не удалось снять паузу раздачи после выбора файла |
| p2p.torrent.16 | librqbit: выбор файла: {e:#} | librqbit: selecting file: {e:#} | torrent.rs:404 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: не удалось применить выбор «только этот файл» (update_only_files) |
| p2p.torrent.17 | librqbit: чтение потока: {e} | librqbit: reading stream: {e} | torrent.rs:469 — причина отказа<br>lowercase, без ограничений<br>P2pError::Network: ошибка чтения из потока librqbit при докачке выбранного FLAC |
| p2p.torrent.18 | librqbit: поток закончился раньше времени, осталось {left} байт | librqbit: stream ended early, {left} bytes remaining | torrent.rs:475 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: поток раздачи закрылся, не отдав все байты файла; `{left}` — остаток в байтах |
| p2p.torrent.19 | BitTorrent: {}/{} файлов выбрано | BitTorrent: {}/{} files selected | torrent.rs:491 — статус<br>lowercase, короткая<br>Строка в колбэке прогресса скачивания: сколько файлов раздачи отслеживается librqbit (первый `{}` — счётчик, второй — всего файлов) |
| p2p.torrent.20 | BitTorrent не имеет встроенного поиска по названию: нужна magnet-ссылка | BitTorrent has no built-in name search: use a magnet link | torrent.rs:529 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: попытка текстового поиска у BitTorrent-провайдера; поиск по названию есть только в Soulseek |
| p2p.torrent.21 | librqbit: получено {actual} из {} байт | librqbit: received {actual} of {} bytes | torrent.rs:546 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: размер файла на диске после докачки не совпал с метаданными; `{}` — ожидаемый размер |
| p2p.torrent.22 | librqbit: поток файла: {e:#} | librqbit: file stream: {e:#} | torrent.rs:641 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: стрим раздачи — не удалось открыть поток выбранного файла (FLAC/WV/APE/WAV) для probe |
| p2p.torrent.23 | librqbit: выбранный файл не имеет сигнатуры {} | librqbit: selected file is missing the {} signature | torrent.rs:653 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: первый кусок файла не совпал с ожидаемой магией формата (fLaC/wvpk/MAC /RIFF); `{}` — ожидаемая сигнатура |
| p2p.torrent.24 | librqbit: ошибка чтения первого куска: {e:#} | librqbit: error reading the first piece: {e:#} | torrent.rs:659 — причина отказа<br>lowercase, без ограничений<br>P2pError::Network: probe перед стартом ffmpeg — ошибка чтения нулевого куска файла |
| p2p.torrent.25 | librqbit: сиды не отдали первый кусок файла за 20 с | librqbit: seeds didn't send the first piece within 20 s | torrent.rs:665 — причина отказа<br>lowercase, без ограничений<br>P2pError::Timeout: STREAM_PROBE_TIMEOUT истёк — мёртвая раздача, стрим не стартует |
| p2p.torrent.26 | librqbit: поток отдал не все байты: {e} | librqbit: stream ended before all bytes arrived: {e} | torrent.rs:710 — причина отказа<br>lowercase, без ограничений<br>P2pError::Network: докачка CUE-листа — ошибка чтения из потока librqbit |
| p2p.torrent.27 | источник не отдал все {size} байт за {CUE_FILE_TIMEOUT:?} | source didn't deliver all {size} bytes within {CUE_FILE_TIMEOUT:?} | torrent.rs:714 — причина отказа<br>lowercase, без ограничений<br>P2pError::Timeout: CUE-лист не докачался за 25 с — источник мёртвый или медленный |
| p2p.torrent.28 | .torrent: поток: {e} | .torrent: stream: {e} | torrent.rs:735 — причина отказа<br>lowercase, без ограничений<br>P2pError::Other: блокирующий поток скачивания .torrent по HTTPS упал (join error) |
| p2p.torrent.29 | .torrent: HTTP {} от {url} | .torrent: HTTP {} from {url} | torrent.rs:740 — причина отказа<br>lowercase, без ограничений<br>P2pError::Unavailable: HTTPS-ответ при скачивании .torrent не 200; `{}` — код ответа, `{url}` — адрес |

### rust/core/src/p2p/trackers.rs (ID: p2p.tracker.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| p2p.tracker.01 | запрос расширен через MusicBrainz | expanded search with MusicBrainz | trackers.rs:213 — лог<br>lowercase, без ограничений<br>debug-лог: результат слабый или запрос в нативном скрипте — поиск повторяется вариантом-алиасом из MusicBrainz; вариант в поле лога |
| p2p.tracker.02 | nyaa: ответ без <item> | Nyaa: no <item> in response | trackers.rs:375 — лог<br>lowercase, без ограничений<br>debug-лог: зеркало Nyaa ответило RSS без раздач (нет элементов `<item>`); зеркало в поле лога |
| p2p.tracker.03 | nyaa: не RSS | Nyaa: not RSS | trackers.rs:377 — лог<br>lowercase, без ограничений<br>debug-лог: зеркало Nyaa ответило не-RSS (например, страница капчи); зеркало и код ответа в полях лога |
| p2p.tracker.04 | пустой адрес Torznab | empty Torznab address | trackers.rs:515, 762 — причина отказа<br>lowercase, без ограничений<br>P2pError::InvalidInput: поиск (515) или проверка endpoint'ов (762) Torznab запущены с пустым адресом |
| p2p.tracker.05 | Torznab: поток поиска: {e} | Torznab: search thread: {e} | trackers.rs:529 — причина отказа<br>lowercase, без ограничений<br>P2pError::Other: блокирующий поток поиска Torznab упал (join error) |
| p2p.tracker.06 | torznab: не 200 | Torznab: status other than 200 | trackers.rs:559 — лог<br>lowercase, без ограничений<br>debug-лог: Torznab endpoint ответил кодом не 200; статус в поле лога |
| p2p.tracker.07 | torznab недоступен | Torznab unavailable | trackers.rs:560 — лог<br>lowercase, без ограничений<br>debug-лог: запрос к Torznab endpoint'у не удался (сеть/таймаут); ошибка в поле лога |
| p2p.tracker.08 | bitsearch недоступен — fallback пропущен | Bitsearch unavailable — skipping fallback | trackers.rs:702 — лог<br>lowercase, без ограничений<br>debug-лог: DHT-fallback Bitsearch недоступен — поиск продолжается без него |
| p2p.tracker.09 | bitsearch: не 200 — fallback пропущен | Bitsearch: status other than 200 — skipping fallback | trackers.rs:708 — лог<br>lowercase, без ограничений<br>debug-лог: Bitsearch ответил кодом не 200 (капча/блокировка) — fallback пропущен; статус в поле лога |
| p2p.tracker.10 | не отвечает: {} | not responding: {} | trackers.rs:777 — подпись<br>lowercase, короткая<br>Итог проверки endpoint'ов Torznab (кнопка «проверить» в настройках): перечисляются адреса, не прошедшие проверку; `{}` — адреса через «; » |
| p2p.tracker.11 | {host}: нет ответа ({e}) | {host}: no response ({e}) | trackers.rs:798 — причина отказа<br>lowercase, без ограничений<br>Проверка endpoint'а Torznab (t=caps): HTTP-запрос не удался; в тексте хост и ошибка запроса |
| p2p.tracker.12 | {host}: это не ответ Torznab (t=caps) | {host}: not a Torznab response (t=caps) | trackers.rs:803 — причина отказа<br>lowercase, без ограничений<br>Проверка endpoint'а: ответ не похож на Torznab XML t=caps (HTML-капча/JSON/страница ошибки) |
| p2p.tracker.13 | {what}, категорий {categories} | {what}, {categories} categories | trackers.rs:823 — подпись<br>lowercase, короткая<br>Успешная проверка endpoint'а: краткая сводка t=caps — `{what}` имя/версия сервера, `{categories}` число категорий |

### rust/core/src/p2p/cue.rs (ID: p2p.cue.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| p2p.cue.01 | в CUE-листе нет треков с INDEX 01 | CUE sheet has no tracks with INDEX 01 | cue.rs:176 — причина отказа<br>lowercase, без ограничений<br>P2pError::NotFound: разбор CUE не нашёл ни одного аудио-трека с INDEX 01 — лист пуст, битый или без аудио-дорожек |

### rust/core/src/p2p/mod.rs (ID: p2p.*)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| p2p.01 | неверный запрос: {0} | invalid request: {0} | mod.rs:42 — причина отказа<br>lowercase, без ограничений<br>Префикс отображения P2pError::InvalidInput — неверные входные данные (locator, magnet, параметры); текст в журнал задач |
| p2p.02 | источник не настроен: {0} | source not configured: {0} | mod.rs:44 — причина отказа<br>lowercase, без ограничений<br>Префикс отображения P2pError::Configuration — источник P2P не настроен (нет логина/пароля, неверный прокси) |
| p2p.03 | сеть: {0} | network: {0} | mod.rs:46 — причина отказа<br>lowercase, без ограничений<br>Префикс отображения P2pError::Network — сетевая ошибка |
| p2p.04 | P2P-источник недоступен: {0} | P2P source unavailable: {0} | mod.rs:48 — причина отказа<br>lowercase, без ограничений<br>Префикс отображения P2pError::Unavailable — источник недоступен (мёртвый пир/раздача, отбраковка) |
| p2p.05 | файл не найден: {0} | file not found: {0} | mod.rs:50 — причина отказа<br>lowercase, без ограничений<br>Префикс отображения P2pError::NotFound — файл/метаданные/трек не найдены |
| p2p.06 | операция отменена | operation canceled | mod.rs:52 — причина отказа<br>lowercase, без ограничений<br>Отображение P2pError::Cancelled — загрузка отменена пользователем или вытеснена победившей попыткой |
| p2p.07 | превышено время ожидания: {0} | timed out: {0} | mod.rs:54 — причина отказа<br>lowercase, без ограничений<br>Префикс отображения P2pError::Timeout — таймаут операции |
| p2p.08 | локальный файл: {0} | local file: {0} | mod.rs:56 — причина отказа<br>lowercase, без ограничений<br>Префикс отображения P2pError::Io — ошибка локальной файловой системы (создание каталогов, чтение/запись) |
| p2p.09 | Soulseek не настроен: укажите логин и пароль в настройках музыки | Soulseek not configured: enter your username and password in music settings | mod.rs:257 — причина отказа<br>lowercase, без ограничений<br>P2pError::Configuration: запрос к Soulseek, когда провайдер не создан (нет логина/пароля) |
| p2p.10 | Soulseek не настроен: текстовый поиск FLAC недоступен | Soulseek not configured: FLAC search by name is unavailable | mod.rs:285 — причина отказа<br>lowercase, без ограничений<br>P2pError::Configuration: текстовый поиск без настроенного Soulseek; движок работает только с magnet |
| p2p.11 | индекс файла раздачи должен быть числом | torrent file index must be a number | mod.rs:352 — причина отказа<br>lowercase, без ограничений<br>P2pError::InvalidInput: суффикс `#file=` в ссылке раздачи не является числом |
| p2p.12 | ожидалась magnet-ссылка | expected a magnet link | mod.rs:362 — причина отказа<br>lowercase, без ограничений<br>P2pError::InvalidInput: torrent_locator получил строку, не начинающуюся с magnet: |
| p2p.13 | FLAC «{}» не найден | FLAC for «{}» not found | mod.rs:458 — причина отказа<br>lowercase, без ограничений<br>Стартовая причина в stream_soulseek; заменяется более информативной после поиска; `{}` — текст запроса «исполнитель название» |
| p2p.14 | пиры не ответили за окно поиска | no peers responded within the search window | mod.rs:570 — причина отказа<br>lowercase, без ограничений<br>Часть итогового сообщения «FLAC не найден»: ни один пир Soulseek не ответил за окно поиска (responses == 0) |
| p2p.15 | ответили пиры: {}, подходящих FLAC: {} | peers responded: {}, matching FLAC files: {} | mod.rs:573 — причина отказа<br>lowercase, без ограничений<br>Часть итогового сообщения: пиры ответили, но подходящих FLAC нет; `{}` — число ответивших пиров и найденных кандидатов |
| p2p.16 | FLAC «{}» не найден: Soulseek: {reason} (поиск идёт волнами — попробуйте перекачать позже) | FLAC for «{}» not found: Soulseek: {reason} (results come in waves — retry later) | mod.rs:578 — причина отказа<br>lowercase, без ограничений<br>Итог неудачного поиска Soulseek; `{}` — текст запроса, `{reason}` — причина из p2p.14/p2p.15; намекает, что повторная попытка нормальна |
| p2p.17 | пустой запрос | empty query | mod.rs:627 — причина отказа<br>lowercase, без ограничений<br>P2pError::NotFound: текстовый запрос к трекерам пуст |
| p2p.18 | FLAC «{text}» на трекерах не найден | FLAC for «{text}» not found on trackers | mod.rs:643 — причина отказа<br>lowercase, без ограничений<br>Итог поиска по трекерам (apibay/Nyaa/Torznab/Bitsearch): подходящей раздачи нет; `{text}` — текст запроса |
| p2p.19 | в раздаче нет подходящей пары CUE + образ | no matching CUE + disc image pair in the torrent | mod.rs:735 — причина отказа<br>lowercase, без ограничений<br>P2pError::NotFound: fallback «CUE + образ» не стартовал — в раздаче нет CUE-листа или к нему не подобрать образ FLAC/WV/APE |
| p2p.20 | в CUE-листе нет трека запроса | no matching track in the CUE sheet | mod.rs:764 — причина отказа<br>lowercase, без ограничений<br>P2pError::NotFound: в разобранном CUE нет трека, совпадающего с запросом (название + исполнитель, длительность ±3 с) |
| p2p.21 | для CUE не нашёлся файл-образ | no disc image found for this CUE sheet | mod.rs:768 — причина отказа<br>lowercase, без ограничений<br>P2pError::NotFound: к выбранному треку CUE не нашёлся файл-образ FLAC/WV/APE в раздаче |
| p2p.22 | CUE+image: стримим только образ выбранного трека | CUE+image: streaming only the disc image for the selected track | mod.rs:775 — лог<br>lowercase, без ограничений<br>info-лог: после разбора CUE стримится только образ, а секция трека вырезается по границам INDEX; индекс/номер/старт в полях лога |
| p2p.23 | P2P: найден локальный SOCKS5-прокси (авто) | P2P: local SOCKS5 proxy found (auto) | mod.rs:1050 — лог<br>lowercase, без ограничений<br>info-лог авто-детекта: найден работающий локальный SOCKS5-прокси (рукопожатие + CONNECT); host/port в полях лога |
| p2p.24 | некорректный адрес SOCKS5 прокси «{trimmed}»: {e} | invalid SOCKS5 proxy address «{trimmed}»: {e} | mod.rs:1179 — причина отказа<br>lowercase, без ограничений<br>P2pError::Configuration: настройка P2P-прокси не парсится как URL; в тексте адрес и причина |
| p2p.25 | поддерживается только схема socks5:// (получено «{}») | only the socks5:// scheme is supported (got «{}») | mod.rs:1183 — причина отказа<br>lowercase, без ограничений<br>P2pError::Configuration: схема адреса P2P-прокси не socks5; `{}` — фактическая схема |
| p2p.26 | не указан хост SOCKS5 прокси | missing SOCKS5 proxy host | mod.rs:1190 — причина отказа<br>lowercase, без ограничений<br>P2pError::Configuration: в адресе P2P-прокси отсутствует хост |
| p2p.27 | не указан порт SOCKS5 прокси | missing SOCKS5 proxy port | mod.rs:1194 — причина отказа<br>lowercase, без ограничений<br>P2pError::Configuration: в адресе P2P-прокси отсутствует порт |
| p2p.28 | ссылка источника не в UTF-8 | source URL isn't valid UTF-8 | mod.rs:1235 — причина отказа<br>lowercase, без ограничений<br>P2pError::InvalidInput: percent-декодирование magnet из `torrent:`-ссылки не дало валидный UTF-8 |

## 12. Browser extension

### extension/manifest.json

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.manifest.description | Кнопка ↓ на YouTube, TikTok, Spotify, SoundCloud, Яндекс Музыке, Apple Music, VK, Deezer, Tidal, Qobuz и Звуке: видео, трек или плейлист сразу уходит в программу Very Good Downloader. | ↓ YouTube, TikTok, Spotify, SoundCloud, Yandex Music, Apple Music, VK, Deezer, Tidal, Qobuz and Zvuk: Video, audio or lists to VGD. | extension/manifest.json:5 — манифест (description)<br>Sentence case, ≤132 симв (норма магазина расширений)<br>Витрина расширения в магазине (Chrome Web Store / AMO); name «Very Good Downloader» латиницей — не переводится |
| ext.manifest.action_default_title | Скачать в Very Good Downloader | Download with Very Good Downloader | extension/manifest.json:13 — манифест (action.default_title)<br>Sentence case, без ограничений<br>Tooltip значка расширения на панели браузера; клик отправляет текущую вкладку в программу |

### extension/background.js (фоновый скрипт)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.bg.err_not_a_link | это не ссылка на страницу | Not a page link | extension/background.js:93 — строка ошибки в ответе download()<br>Sentence case, без ограничений<br>Фоновый скрипт: URL не http(s), в очередь не отправляется |
| ext.bg.err_login_window | это окно входа, а не загрузка | This is a sign-in window, not a download | extension/background.js:96 — строка ошибки в ответе download()<br>Sentence case, без ограничений<br>URL с меткой #vgd-login (окно входа для передачи кук программе) не является загрузкой |
| ext.bg.err_bandcamp_home | откройте на Bandcamp трек или альбом | Open a track or album on Bandcamp | extension/background.js:99 — строка ошибки в ответе download()<br>Sentence case, без ограничений<br>Открыта главная bandcamp.com без трека/альбома |
| ext.bg.err_sc_showcase | откройте на SoundCloud трек, плейлист или профиль | Open a track, playlist or profile on SoundCloud | extension/background.js:103 — строка ошибки в ответе download()<br>Sentence case, без ограничений<br>Витринный раздел SoundCloud (stream, discover, charts…) без трека/сета/профиля |
| ext.bg.menu_link | Скачать ссылку в Very Good Downloader | Download link with Very Good Downloader | extension/background.js:133 — пункт контекстного меню (id vgd-link, contexts: link)<br>Sentence case, без ограничений<br>Контекстное меню браузера: правый клик на любой ссылке на любой странице |
| ext.bg.menu_page | Скачать видео со страницы в Very Good Downloader | Download page video with Very Good Downloader | extension/background.js:138 — пункт контекстного меню (id vgd-page, contexts: page/video/image)<br>Sentence case, без ограничений<br>Контекстное меню браузера: правый клик на странице/видео/картинке |
| ext.bg.err_cookies_denied | браузер не дал доступ к кукам | Browser denied access to cookies | extension/background.js:190 — строка ошибки syncCookies(); реально показывается через login.js:40<br>Sentence case, без ограничений<br>Вход в аккаунт (YouTube/SoundCloud/Bandcamp): chrome.cookies недоступен; текст попадает в уведомление login.js «Не удалось передать вход: …» |

### extension/common.js (общий код всех сайтов: кнопка ↓, тосты)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.common.default_button_title | Скачать в Very Good Downloader | Download with Very Good Downloader | extension/common.js:16 — tooltip/aria-label кнопки на сайте (title по умолчанию)<br>Sentence case, без ограничений (tooltip)<br>Все сайты из манифеста: подсказка у кнопки-стрелки ↓, если сайт не передал свой title |
| ext.common.toast_done | what + " — скачано ✓" + (s.text ? " (" + s.text + ")" : "") | what + " — downloaded ✓" + (s.text ? " (" + s.text + ")" : "") | extension/common.js:61 — тост<br>Sentence case, без ограничений<br>Все сайты: программа сообщила state=done; what — «ссылка»/«трек»/«N треков» и т.п.; доп. текст — ответ программы |
| ext.common.toast_error | what + " — не скачалось: " + (s.text \|\| "ошибка") | what + " — download failed: " + (s.text \|\| "error") | extension/common.js:62 — тост<br>Sentence case, без ограничений<br>Все сайты: state=error; «ошибка» — если программа не прислала текст |
| ext.common.toast_send_failed | не удалось отправить в программу | Couldn't send to the app | extension/common.js:74 — тост<br>Sentence case, без ограничений<br>Все сайты: фон не ответил или вернул ok:false |
| ext.common.toast_queued | what + " — в очереди Very Good Downloader" | what + " — queued in Very Good Downloader" | extension/common.js:76 — тост<br>Sentence case, без ограничений<br>Все сайты: ссылка/список приняты программой (POST /add) |
| ext.common.toast_launching | запускаю Very Good Downloader в фоне… | Starting Very Good Downloader in the background… | extension/common.js:79 — тост (kind=wait, до 15 с)<br>Sentence case, без ограничений<br>Все сайты: программа закрыта — запускаем через vgd:// (вкладка launch.html) |
| ext.common.what_link | ссылка | Link | extension/common.js:92 — параметр what по умолчанию<br>Sentence case<br>Все сайты: «что качаем», если вызывающий не указал; входит в тосты «ссылка — в очереди…» |
| ext.common.what_track | трек | Track | extension/common.js:101 — параметр what для одиночного трека<br>Sentence case<br>Spotify/VK: отправлен список из 1 трека; входит в тосты «трек — в очереди…» |
| ext.common.what_tracks_n | ${tracks.length} треков | ${tracks.length} tracks | extension/common.js:101 — параметр what (JS template literal)<br>Sentence case<br>Spotify/VK: список из N>1 треков; тост вида «5 треков — в очереди…» |

### extension/spotify.js (Spotify)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.site.spotify.toast_collecting_total | `собираю треки: ${seen.size} из ${total}…` | `Collecting tracks: ${seen.size} of ${total}…` | extension/spotify.js:186 — тост (wait, обновляется при прокрутке)<br>Sentence case, без ограничений<br>Spotify: сбор виртуального плейлиста/альбома, когда итог известен из заголовка («201 трек») |
| ext.site.spotify.toast_collecting | `собираю треки: ${seen.size}…` | `Collecting tracks: ${seen.size}…` | extension/spotify.js:186 — тост (wait)<br>Sentence case, без ограничений<br>Spotify: сбор списка, когда итог по заголовку не найден |
| ext.site.spotify.toast_no_tracks | не нашёл треков на странице | No tracks found on this page | extension/spotify.js:212 — тост (err)<br>Sentence case, без ограничений<br>Spotify: после прокрутки не собрано ни одного трека (дословно совпадает с vk.js:194 и lists.js:204) |
| ext.site.spotify.toast_collected | `собрал ${tracks.length} из ${total} — отправляю` | `Collected ${tracks.length} of ${total} — sending` | extension/spotify.js:213 — тост (wait)<br>Sentence case, без ограничений<br>Spotify: собрали меньше треков, чем заявлено в заголовке |
| ext.site.spotify.native_btn_title | Скачать в Very Good Downloader | Download with Very Good Downloader | extension/spotify.js:224 — tooltip перехваченной родной кнопки Spotify (title)<br>Sentence case, без ограничений (tooltip)<br>Spotify: нативная кнопка «Download» в строке действий плейлиста теперь работает через VGD |
| ext.site.spotify.player_btn_title | Скачать этот трек в Very Good Downloader | Download this track with Very Good Downloader | extension/spotify.js:255 — tooltip кнопки в плеере внизу (title)<br>Sentence case, без ограничений (tooltip)<br>Spotify: кнопка ↓ в виджете «сейчас играет» |
| ext.site.spotify.toast_no_track_playing | не понял, какой трек играет | No track detected in the player, so nothing was sent | extension/spotify.js:263 — тост (err)<br>Sentence case, без ограничений<br>Spotify: в плеере не найдено название играющего трека |
| ext.site.spotify.artist_btn_title | Скачать всю дискографию в Very Good Downloader | Download the full discography with Very Good Downloader | extension/spotify.js:276 — tooltip кнопки на странице исполнителя (title)<br>Sentence case, без ограничений (tooltip)<br>Spotify: страница исполнителя, кнопка рядом с «Добавить в медиатеку» |
| ext.site.spotify.what_discography | дискография | Discography | extension/spotify.js:277 — параметр what<br>Sentence case<br>Spotify: входит в тосты «дискография — в очереди…» |
| ext.site.spotify.bar_btn_title_track | Скачать трек в Very Good Downloader | Download track with Very Good Downloader | extension/spotify.js:285 — tooltip кнопки в строке действий (title)<br>Sentence case, без ограничений (tooltip)<br>Spotify: страница отдельного трека |
| ext.site.spotify.bar_btn_title | Скачать в Very Good Downloader | Download with Very Good Downloader | extension/spotify.js:285 — tooltip кнопки в строке действий (title)<br>Sentence case, без ограничений (tooltip)<br>Spotify: страница плейлиста/альбома, когда нативной кнопки Download нет |
| ext.site.spotify.what_track | трек | Track | extension/spotify.js:286 — параметр what<br>Sentence case<br>Spotify: страница трека; входит в тосты |
| ext.site.spotify.row_btn_title | Скачать трек в Very Good Downloader | Download track with Very Good Downloader | extension/spotify.js:297 — tooltip кнопки в строке списка (title)<br>Sentence case, без ограничений (tooltip)<br>Spotify: кнопка ↓ слева от длительности у каждого трека плейлиста/альбома |

### extension/soundcloud.js (SoundCloud)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.site.soundcloud.what_set | плейлист | Playlist | extension/soundcloud.js:168 — параметр what<br>Sentence case<br>SoundCloud: URL содержит /sets/; входит в тосты «плейлист — в очереди…» |
| ext.site.soundcloud.what_track | трек | Track | extension/soundcloud.js:168 — параметр what<br>Sentence case<br>SoundCloud: страница/карточка отдельного трека; входит в тосты |
| ext.site.soundcloud.set_btn_title | Скачать плейлист в Very Good Downloader | Download playlist with Very Good Downloader | extension/soundcloud.js:178 — tooltip кнопки (title)<br>Sentence case, без ограничений (tooltip)<br>SoundCloud: кнопка ↓ в ряду Like/Repost/Share у плейлиста (сета) |
| ext.site.soundcloud.btn_title | Скачать в Very Good Downloader | Download with Very Good Downloader | extension/soundcloud.js:178 — tooltip кнопки (title)<br>Sentence case, без ограничений (tooltip)<br>SoundCloud: кнопка ↓ у страницы/карточки трека |

### extension/vk.js (VK Музыка)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.site.vk.toast_collecting | `собираю треки: ${n}…` | `Collecting tracks: ${n}…` | extension/vk.js:122 — тост (wait)<br>Sentence case, без ограничений<br>VK Музыка: прокрутка длинного плейлиста для сбора всех строк (запасной путь, если API не сработал) |
| ext.site.vk.toast_taking_track | беру трек из VK… | Getting track from VK… | extension/vk.js:159 — тост (wait)<br>Sentence case, без ограничений<br>VK Музыка: отправка одного трека с получением ссылок на звук |
| ext.site.vk.toast_taking_tracks | `беру ${tracks.length} треков из VK…` | `Getting ${tracks.length} tracks from VK…` | extension/vk.js:159 — тост (wait, template literal)<br>Sentence case, без ограничений<br>VK Музыка: отправка списка треков |
| ext.site.vk.console_streams | `[Very Good Downloader] VK: ссылки на звук для ${n} из ${out.length}, остальные программа найдёт сама` | `[Very Good Downloader] VK: Audio links for ${n} of ${out.length}, the app will find the rest` | extension/vk.js:169 — console.info (диагностика)<br>Sentence case, без ограничений<br>VK Музыка: сообщение в консоли DevTools, когда часть треков ушла без прямых ссылок на звук |
| ext.site.vk.toast_playlist_api | получаю плейлист из VK… | Getting playlist from VK… | extension/vk.js:176 — тост (wait)<br>Sentence case, без ограничений<br>VK Музыка: запрос всего плейлиста через API страницы (vk-main.js) |
| ext.site.vk.toast_no_tracks | не нашёл треков на странице | No tracks found on this page | extension/vk.js:194 — тост (err)<br>Sentence case, без ограничений<br>VK Музыка: после прокрутки не найдено ни одного трека (дословно совпадает с spotify.js:212 и lists.js:204) |
| ext.site.vk.row_btn_title | Скачать трек в Very Good Downloader | Download track with Very Good Downloader | extension/vk.js:263 — tooltip кнопки в строке трека (title)<br>Sentence case, без ограничений (tooltip)<br>VK Музыка: кнопка ↓ в ряду действий каждого трека |
| ext.site.vk.toast_unknown_track | не понял, что это за трек | No track title found, so nothing was sent | extension/vk.js:266 — тост (err)<br>Sentence case, без ограничений<br>VK Музыка: не удалось прочитать название трека из строки |
| ext.site.vk.menu_playlist | Скачать плейлист | Download playlist | extension/vk.js:294 — пункт меню у кнопки шапки<br>Sentence case, ≤1–2 коротких слова<br>VK Музыка: раскрывающееся меню кнопки в шапке плейлиста/альбома; весь плейлист уходит в программу |
| ext.site.vk.menu_cover | Скачать обложку | Download cover | extension/vk.js:295 — пункт меню у кнопки шапки<br>Sentence case, ≤1–2 коротких слова<br>VK Музыка: то же меню; обложка сохраняется в «Загрузки» браузера (chrome.downloads) |
| ext.site.vk.toast_no_cover | обложку не нашёл | Cover art not found | extension/vk.js:300 — тост (err)<br>Sentence case, без ограничений<br>VK Музыка: у плейлиста не найдено изображение обложки |
| ext.site.vk.toast_cover_saved | обложка сохранена в «Загрузки» | Cover art saved to «Downloads» | extension/vk.js:302 — тост (ok)<br>Sentence case, без ограничений<br>VK Музыка: обложка отправлена в загрузки браузера; «Загрузки» — имя папки браузера |
| ext.site.vk.toast_cover_failed | не удалось сохранить обложку | Couldn't save cover art | extension/vk.js:302 — тост (err)<br>Sentence case, без ограничений<br>VK Музыка: chrome.downloads вернул ошибку |
| ext.site.vk.menu_tracklist | Скачать список треков (.txt) | Tracklist (.txt) | extension/vk.js:305 — пункт меню у кнопки шапки<br>Sentence case, ≤1–2 коротких слова<br>VK Музыка: то же меню; скачивает .txt со списком вида «1. Исполнитель — Название» |
| ext.site.vk.toast_list_done | `список: ${tracks.length} треков` | `Tracklist: ${tracks.length} tracks` | extension/vk.js:314 — тост (ok)<br>Sentence case, без ограничений<br>VK Музыка: .txt со списком сформирован и скачан |
| ext.site.vk.head_btn_title | Скачать в Very Good Downloader | Download with Very Good Downloader | extension/vk.js:334 — tooltip кнопки шапки (title)<br>Sentence case, без ограничений (tooltip)<br>VK Музыка: кнопка в шапке плейлиста/альбома рядом с «Слушать» (открывает меню из трёх пунктов) |
| ext.site.vk.artist_btn_title | Скачать всю дискографию в Very Good Downloader | Download the full discography with Very Good Downloader | extension/vk.js:353 — tooltip кнопки на странице исполнителя (title)<br>Sentence case, без ограничений (tooltip)<br>VK Музыка: кнопка рядом с «Слушать» на странице исполнителя; дискография ищется через каталог Deezer |
| ext.site.vk.toast_no_artist_name | не понял имя исполнителя | Couldn't read the artist name | extension/vk.js:355 — тост (err)<br>Sentence case, без ограничений<br>VK Музыка: не удалось прочитать имя исполнителя со страницы |
| ext.site.vk.what_discography | `дискография «${name}»` | `Discography for «${name}»` | extension/vk.js:356 — параметр what (template literal)<br>Sentence case, без ограничений<br>VK Музыка: входит в тосты вида «дискография «Имя» — в очереди…» |
| ext.site.vk.artist_btn_text | Дискография | Discography | extension/vk.js:358 — видимый текст кнопки (span.vgd-vk-text)<br>Sentence case, ≤1–2 коротких слова<br>VK Музыка: надпись на кнопке рядом с «Слушать» на странице исполнителя |

### extension/yandex.js (Яндекс Музыка)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.site.yandex.kind_track | трек | Track | extension/yandex.js:22, 73 — kind страницы / what кнопки строки<br>Sentence case<br>Яндекс Музыка: входит в тосты и в tooltip «Скачать трек …» |
| ext.site.yandex.kind_album | альбом | Album | extension/yandex.js:23 — kind<br>Sentence case<br>Яндекс Музыка: страница альбома; what для тостов |
| ext.site.yandex.kind_artist | исполнитель | Artist | extension/yandex.js:24 — kind (также сравнение в :52)<br>Sentence case<br>Яндекс Музыка: страница исполнителя; what для тостов |
| ext.site.yandex.kind_playlist | плейлист | Playlist | extension/yandex.js:25 — kind<br>Sentence case<br>Яндекс Музыка: страница плейлиста; what для тостов |
| ext.site.yandex.head_btn_title | `Скачать ${kind === "исполнитель" ? "все треки исполнителя" : kind} в Very Good Downloader` | `Download ${kind === "исполнитель" ? "все треки исполнителя" : kind} with Very Good Downloader` | extension/yandex.js:52 — tooltip кнопки шапки (title, template literal)<br>Sentence case, без ограничений (tooltip)<br>Яндекс Музыка: кнопка ↓ в шапке страницы трека/альбома/плейлиста/исполнителя |
| ext.site.yandex.head_btn_title_artist | все треки исполнителя | all tracks by this artist | extension/yandex.js:52 — часть tooltip кнопки шапки<br>Sentence case<br>Яндекс Музыка: подставляется в шаблон на странице исполнителя |
| ext.site.yandex.row_btn_title | Скачать трек в Very Good Downloader | Download track with Very Good Downloader | extension/yandex.js:73 — tooltip кнопки в строке трека (title)<br>Sentence case, без ограничений (tooltip)<br>Яндекс Музыка: кнопка ↓ в ряду трека рядом с «Нравится»/«…» |
| ext.site.yandex.float_btn_title | Скачать в Very Good Downloader | Download with Very Good Downloader | extension/yandex.js:87 — tooltip запасной кнопки (title)<br>Sentence case, без ограничений (tooltip)<br>Яндекс Музыка: круглая кнопка в углу, когда шапку не удалось найти |
| ext.site.yandex.what_fallback | ссылка | Link | extension/yandex.js:87 — what по умолчанию<br>Sentence case<br>Яндекс Музыка: если kind не определён; входит в тосты |

### extension/youtube.js (YouTube / YouTube Music)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.site.youtube.title_watch | Скачать видео в Very Good Downloader | Download video with Very Good Downloader | extension/youtube.js:29 — tooltip кнопки (TITLES.watch)<br>Sentence case, без ограничений (tooltip)<br>YouTube: круглая кнопка в ряду «Нравится / Поделиться» под видео |
| ext.site.youtube.title_shorts | Скачать Short в Very Good Downloader | Download Short with Very Good Downloader | extension/youtube.js:30 — tooltip кнопки (TITLES.shorts)<br>Sentence case, без ограничений (tooltip)<br>YouTube: кнопка в боковой колонке Shorts |
| ext.site.youtube.title_playlist | Скачать плейлист в Very Good Downloader | Download playlist with Very Good Downloader | extension/youtube.js:31 — tooltip кнопки (TITLES.playlist)<br>Sentence case, без ограничений (tooltip)<br>YouTube: страница плейлиста — запасная круглая кнопка в правом нижнем углу |
| ext.site.youtube.title_channel | Скачать канал в Very Good Downloader | Download channel with Very Good Downloader | extension/youtube.js:32 — tooltip кнопки (TITLES.channel)<br>Sentence case, без ограничений (tooltip)<br>YouTube: страница канала — запасная круглая кнопка в углу |
| ext.site.youtube.what_playlist | плейлист | Playlist | extension/youtube.js:36 — параметр what<br>Sentence case<br>YouTube: страница плейлиста; входит в тосты (дословно совпадает со sc:168, yandex:25, apple:19) |
| ext.site.youtube.what_channel | канал | Channel | extension/youtube.js:36 — параметр what<br>Sentence case<br>YouTube: страница канала; входит в тосты |
| ext.site.youtube.what_video | видео | Video | extension/youtube.js:36 — параметр what (watch/shorts)<br>Sentence case<br>YouTube: обычное видео и Shorts; входит в тосты (дословно совпадает с tiktok.js:36, 46) |

### extension/tiktok.js (TikTok)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.site.tiktok.video_btn_title | Скачать видео в Very Good Downloader | Download video with Very Good Downloader | extension/tiktok.js:34, 45, 53 — tooltip кнопки (title)<br>Sentence case, без ограничений (tooltip)<br>TikTok: кнопка ↓ в колонке «лайк / комментарии / поделиться» и запасная кнопка в углу на странице видео (дословно совпадает с youtube.js:29) |
| ext.site.tiktok.profile_btn_title | Скачать все видео автора в Very Good Downloader | Download all videos from this creator with Very Good Downloader | extension/tiktok.js:45, 53 — tooltip кнопки (title)<br>Sentence case, без ограничений (tooltip)<br>TikTok: страница профиля — круглая кнопка в углу (все видео автора) |
| ext.site.tiktok.what_video | видео | Video | extension/tiktok.js:36, 46 — параметр what<br>Sentence case<br>TikTok: одно видео; входит в тосты |
| ext.site.tiktok.what_profile | профиль | Profile | extension/tiktok.js:46 — параметр what<br>Sentence case<br>TikTok: все видео автора профиля; входит в тосты |
| ext.site.tiktok.toast_unknown_video | не понял, какое это видео | No video found, so nothing was sent | extension/tiktok.js:37 — тост (err)<br>Sentence case, без ограничений<br>TikTok: рядом с кнопкой не найдено видео/фото |

### extension/apple.js (Apple Music)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.site.apple.kind_track | трек | Track | extension/apple.js:17, 38 — kind / what кнопки строки<br>Sentence case<br>Apple Music: страница трека (?i=…) и what кнопки в строке; входит в тосты |
| ext.site.apple.kind_album | альбом | Album | extension/apple.js:18 — kind<br>Sentence case<br>Apple Music: страница альбома; what для тостов |
| ext.site.apple.kind_playlist | плейлист | Playlist | extension/apple.js:19 — kind<br>Sentence case<br>Apple Music: страница плейлиста; what для тостов |
| ext.site.apple.kind_artist | исполнитель | Artist | extension/apple.js:20 — kind<br>Sentence case<br>Apple Music: страница исполнителя; what для тостов |
| ext.site.apple.head_btn_title | `Скачать ${k} в Very Good Downloader` | `Download ${k} with Very Good Downloader` | extension/apple.js:30 — tooltip кнопки шапки (title, template literal)<br>Sentence case, без ограничений (tooltip)<br>Apple Music: кнопка ↓ в ряду «Воспроизвести / Перемешать» в шапке альбома/плейлиста/трека/исполнителя |
| ext.site.apple.row_btn_title | Скачать трек в Very Good Downloader | Download track with Very Good Downloader | extension/apple.js:38 — tooltip кнопки в строке (title)<br>Sentence case, без ограничений (tooltip)<br>Apple Music: кнопка ↓ у каждого трека в списке песен |

### extension/lists.js (списки треков: Deezer, Tidal, Qobuz, Звук, Beatport, Amazon Music, KHInsider)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.lists.service_zvuk | Звук | Zvuk | extension/lists.js:14 — имя сервиса (payload.service, уходит в программу; также fallback названия списка :180)<br>Бренд: официальное русское название zvuk.com — вероятно, не переводить<br>Кнопка «↓ список» на zvuk.com; имя сервиса передаётся программе вместе со списком треков |
| ext.lists.service_fallback | Музыка | Music | extension/lists.js:21 — имя сервиса по умолчанию (payload.service)<br>Sentence case<br>Кнопка «↓ список» на сайте, не попавшем в список SERVICES; имя уходит в программу |
| ext.lists.toast_collecting | `собираю треки: ${seen.size}…` | `Collecting tracks: ${seen.size}…` | extension/lists.js:161 — тост (wait)<br>Sentence case, без ограничений<br>Deezer/Tidal/Qobuz/Звук/Beatport/Amazon/KHInsider: прокрутка виртуального списка до конца |
| ext.lists.btn_title | Отправить список треков в Very Good Downloader (звук программа найдёт сама) | Send tracklist to Very Good Downloader (the app will find the audio) | extension/lists.js:197 — tooltip кнопки (title)<br>Sentence case, без ограничений (tooltip)<br>Те же сервисы: подсказка у кнопки «↓ список» внизу слева; звук ищется в других источниках (VK, Яндекс, YouTube Music…) |
| ext.lists.toast_no_tracks | не нашёл треков на странице | No tracks found on this page | extension/lists.js:204 — тост (err)<br>Sentence case, без ограничений<br>Те же сервисы: не собрано ни одного трека (дословно совпадает с spotify.js:212 и vk.js:194) |
| ext.lists.btn_text_track | ↓ трек в VGD | ↓ Track | extension/lists.js:210 — видимый текст кнопки<br>Sentence case, ≤1–2 коротких слова<br>Те же сервисы: надпись на кнопке, когда на странице один трек |
| ext.lists.btn_text_list | ↓ список в VGD | ↓ Tracklist | extension/lists.js:210 — видимый текст кнопки<br>Sentence case, ≤1–2 коротких слова<br>Те же сервисы: надпись на кнопке со списком треков |

### extension/login.js (вход в аккаунт для программы)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.login.toast_ok | `Вход в ${site} передан в Very Good Downloader ✓` | `${site} sign-in sent to Very Good Downloader ✓` | extension/login.js:36 — уведомление (say(), зелёный блок 7 с внизу справа)<br>Sentence case, без ограничений<br>YouTube/SoundCloud/Bandcamp: вкладка открыта по метке #vgd-login, куки переданы программе; ${site} = «YouTube»/«SoundCloud»/«Bandcamp» (латиницей, не переводится) |
| ext.login.toast_not_logged | `Вы не вошли в ${site} в этом браузере — войдите и обновите страницу.` | `You're not signed in to ${site} in this browser — sign in and refresh the page.` | extension/login.js:37 — уведомление (say(), красный блок)<br>Sentence case, без ограничений<br>То же: куки сохранены, но признака входа в них нет |
| ext.login.toast_unwanted | `В программе вход в ${site} выключен — включите в «Настройки → аккаунты».` | `${site} sign-in is turned off in the app — enable it in «settings → accounts».` | extension/login.js:38 — уведомление (say(), красный блок)<br>Sentence case, без ограничений<br>То же: программа ответила unwanted (опция «брать звук от аккаунта» выключена); «Настройки → аккаунты» — раздел в программе VGD |
| ext.login.toast_offline | Very Good Downloader не запущен — откройте программу и нажмите «войти через браузер» ещё раз. | Very Good Downloader isn't running — open the app and click «browser sign-in» again. | extension/login.js:39 — уведомление (say(), красный блок)<br>Sentence case, без ограничений<br>То же: программа не отвечает; «войти через браузер» — название кнопки в программе VGD |
| ext.login.toast_failed | "Не удалось передать вход: " + (res.error \|\| "ошибка") | "Couldn't send sign-in: " + (res.error \|\| "error") | extension/login.js:40 — уведомление (say(), красный блок)<br>Sentence case, без ограничений<br>То же: прочие ошибки; сюда подставляется ext.bg.err_cookies_denied; «ошибка» — если текста нет |

### extension/launch.html + extension/launch.js (вкладка запуска программы)

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| ext.launch.msg_starting | запускаю very good downloader в фоне… | Starting Very Good Downloader in the background… | extension/launch.html:17 — текст во временной вкладке (div#msg)<br>Sentence case, без ограничений (сейчас намеренно всё со строчной — стиль «терминала», моноширинный шрифт)<br>Вкладка расширения, открываемая когда программа закрыта: запуск её через vgd:// |
| ext.launch.hint_open | если браузер спросит «открыть приложение?» — нажмите «открыть» и отметьте «всегда разрешать». вкладка закроется сама. | If the browser asks «Open app?» — click «Open» and check «Always allow». This tab will close automatically. | extension/launch.html:18–19 — подсказка (div#hint; в исходнике две строки одного абзаца)<br>Sentence case, без ограничений (сейчас — всё со строчной)<br>Та же вкладка: подсказка про диалог внешнего протокола у браузера/Windows |
| ext.launch.msg_done | готово — ссылка в очереди, о скачанном скажет уведомление windows ✓ | Done — link queued, Windows will notify you when the download finishes ✓ | extension/launch.js:30 — текст во временной вкладке (div#msg)<br>Sentence case, без ограничений (сейчас — всё со строчной)<br>Та же вкладка: программа ответила на /ping, ссылка принята в очередь |
| ext.launch.msg_failed | программа не запустилась | The app didn't start | extension/launch.js:35 — текст во временной вкладке (div#msg)<br>Sentence case, без ограничений (сейчас — всё со строчной)<br>Та же вкладка: 50 попыток /ping (15 с) не удались |
| ext.launch.hint_manual | откройте very good downloader вручную, в «настройки» → «расширение для браузера» нажмите «включить запуск» и попробуйте ещё раз. | Open Very Good Downloader manually, go to «settings» → «browser extension» and click «enable launch» before trying again. | extension/launch.js:37 — подсказка (div#hint; в конце строки пробел)<br>Sentence case, без ограничений (сейчас — всё со строчной)<br>Та же вкладка при неудаче; «включить запуск» — кнопка в настройках программы VGD |
| ext.launch.link_retry | повторить | Retry | extension/launch.js:40 — текст ссылки внутри подсказки<br>Sentence case, ≤1–2 коротких слова<br>Та же вкладка при неудаче: клик повторяет попытку vgd:// |

## 13. Spicetify

### Контекстное меню

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| spicetify.menu.download | Скачать в Very Good Downloader | Download to VGD | vgd.js:22 (константа `NAME`); применения: vgd.js:483 — пункт меню; vgd.js:493, 570, 711 — кнопки<br>Sentence case, ≤1–3 коротких слова (правило для пунктов меню Spotify; сейчас 4 слова из-за имени программы)<br>Пункт контекстного меню правой кнопки на треке, выделенных треках, альбоме, плейлисте, исполнителе и «Любимых треках» (фильтр `can`, vgd.js:478–483); тот же текст служит tooltip и aria-label всех кнопок |

### Уведомления

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| spicetify.notify.collect.selected | `Собираю ${uris.length} трек(ов)…` | `Collecting ${uris.length} track(s)…` | vgd.js:439 — уведомление (прогресс)<br>Sentence case, без ограничений<br>Скачивание нескольких выделенных в треклисте треков: старт сбора сведений через Web API |
| spicetify.notify.collect.playlist | Собираю плейлист… | Collecting playlist tracks… | vgd.js:448 — уведомление (прогресс)<br>Sentence case, без ограничений<br>Пункт меню/кнопка на плейлисте: постраничный сбор треков плейлиста |
| spicetify.notify.collect.album | Собираю альбом… | Collecting album tracks… | vgd.js:453 — уведомление (прогресс)<br>Sentence case, без ограничений<br>Пункт меню/кнопка на альбоме: постраничный сбор треков альбома |
| spicetify.notify.collect.liked | Собираю «Любимые треки»… | Collecting «Liked Songs»… | vgd.js:468 — уведомление (прогресс)<br>Sentence case, без ограничений<br>Пункт меню/кнопка на странице «Любимых треков» (collection/tracks) |
| spicetify.notify.collect.checking | Проверяю недоступные треки в списке… | Checking for unavailable tracks… | vgd.js:695 — уведомление (прогресс)<br>Sentence case, без ограничений<br>Перед отправкой плейлиста/альбома идёт проход по DOM (collectDomTracks), чтобы добрать недоступные (серые) треки |
| spicetify.notify.launching | Запускаю Very Good Downloader в фоне… | Starting Very Good Downloader in the background… | vgd.js:112 — уведомление<br>Sentence case, без ограничений<br>Программа не ответила на ping http://127.0.0.1:38517 — скрипт запускает её по ссылке vgd:// и ждёт ответа порта до 12 с |
| spicetify.notify.notInstalled | Very Good Downloader не установлен или не запустился — открываю страницу установки | Very Good Downloader isn't installed or didn't start — opening the install page | vgd.js:171 — уведомление (ошибка)<br>Sentence case, без ограничений<br>Программа так и не ответила — открывается страница релизов GitHub (openDownloadPage) |
| spicetify.status.queued | `${what} — в очереди Very Good Downloader` | `${what} — queued in Very Good Downloader` | vgd.js:199 — уведомление (статус)<br>Sentence case, без ограничений<br>Заявка принята POST /add; ${what} — имя трека/списка, напр. «Название плейлиста»: 150 трек(ов) |
| spicetify.status.done | `${what} — скачано ✓ (${s.text})` | `${what} — downloaded ✓ (${s.text})` | vgd.js:165 — уведомление (итог)<br>Sentence case, без ограничений<br>Программа сообщила state=done; часть « (${s.text})» показывается только при наличии текста от программы |
| spicetify.status.error | `${what} — не скачалось: ${s.text}` | `${what} — download failed: ${s.text}` | vgd.js:166 — уведомление (итог, ошибка)<br>Sentence case, без ограничений<br>Программа сообщила state=error; при пустом ${s.text} подставляется «ошибка» (см. spicetify.status.error.fallback) |
| spicetify.status.error.fallback | ошибка | Error | vgd.js:166 — подстановка в уведомлении об ошибке<br>Sentence case<br>Текст по умолчанию, когда программа не вернула описание ошибки |
| spicetify.notify.sendFailed | `Не удалось отправить в программу: ${e.message}` | `Couldn't send to the app: ${e.message}` | vgd.js:202 — уведомление (ошибка)<br>Sentence case, без ограничений<br>POST /add упал (сеть/HTTP/таймаут) — показывается текст исключения |
| spicetify.notify.noTracks | Не нашёл треков для скачивания | No tracks found to download | vgd.js:208 — уведомление (ошибка)<br>Sentence case, без ограничений<br>sendList получил пустой список (сбор вернул 0 треков) |
| spicetify.notify.listCount | `${what}: ${list.length} трек(ов)` | `${what}: ${list.length} track(s)` | vgd.js:209 — метка what (template literal)<br>Sentence case, без ограничений<br>Формируется в sendList и далее входит в уведомления «в очереди / скачано / не скачалось» |
| spicetify.notify.unsupported | Это нельзя скачать | This item can't be downloaded | vgd.js:471 — уведомление (ошибка)<br>Sentence case, без ограничений<br>Пункт меню вызван на элементе, который не трек/плейлист/альбом/исполнитель/«Любимые треки» (фильтр can не пропускает остальное, но срабатывает fallback) |
| spicetify.notify.failed | `Ошибка: ${e.message}` | `Error: ${e.message}` | vgd.js:473 — уведомление (ошибка)<br>Sentence case, без ограничений<br>Любое непойманное исключение внутри download() |
| spicetify.notify.nothingPlaying | Сейчас ничего не играет | Nothing is playing | vgd.js:495 — уведомление (ошибка)<br>Sentence case, без ограничений<br>Клик по кнопке в панели плеера (Playbar), когда активного трека нет |
| spicetify.notify.trackParseFailed | Не удалось прочитать название трека | Couldn't read the track title | vgd.js:578 — уведомление (ошибка)<br>Sentence case, без ограничений<br>Клик по кнопке в строке треклиста, когда из DOM-строки не удалось извлечь название |
| spicetify.notify.what.selected | Выбранные треки | Selected tracks | vgd.js:440 — метка what<br>Sentence case, без ограничений<br>what для списка выделенных треков; входит в статусы «в очереди / скачано / не скачалось» |
| spicetify.notify.what.track | Трек | Track | vgd.js:445 — метка what<br>Sentence case<br>Сведения о треке не получены — отправляется только ссылка open.spotify.com/track/…; what по умолчанию |
| spicetify.notify.what.album | Альбом | Album | vgd.js:460 — метка what<br>Sentence case<br>Сбор альбома упал — отправляется только ссылка на альбом; what по умолчанию |
| spicetify.notify.what.discography | Дискография | Discography | vgd.js:465 — метка what<br>Sentence case<br>what при отправке ссылки на исполнителя (дискографию собирает сама программа) |
| spicetify.notify.what.liked | «Любимые треки» | «Liked Songs» | vgd.js:469 — метка what<br>Sentence case<br>what для «Любимых треков»; кавычки-ёлочки « » входят в саму строку |

### Прочее

| ID ключа | RU | EN | Файл/Контекст |
|---|---|---|---|
| spicetify.list.selectedTracks | Spotify — выбранные треки | Spotify — selected tracks | vgd.js:440 — имя списка (поле name)<br>Sentence case, без ограничений<br>Отправляется в POST /add — название списка в приложении Very Good Downloader |
| spicetify.list.liked | Любимые треки | Liked Songs | vgd.js:469 — имя списка (поле name)<br>Sentence case<br>Поле name в POST /add для «Любимых треков» (без кавычек; кавычки — только в what, см. spicetify.notify.what.liked) |
| spicetify.list.albumFallback | Альбом | Album | vgd.js:369, 458 — запасное имя альбома; vgd.js:460 — метка what<br>Sentence case<br>Если название альбома не получено из API/DOM: имя списка в VGD (369, 458) и what в уведомлениях (460) |
| spicetify.list.playlistFallback | Плейлист | Playlist | vgd.js:449 — запасное имя плейлиста<br>Sentence case<br>Если название не получено (заголовок h1 пуст): имя списка в VGD и часть what («Плейлист»: N трек(ов)) |
| spicetify.dev.gqlMissing | `нет ${name}` | `нет ${name}` | vgd.js:216 — текст Error (служебное)<br>не переводится (служебное)<br>Ошибка «нет <имя GraphQL-запроса>»; перехватывается молча, пользователю не показывается |
| spicetify.dev.emptyPlaylist | пусто | пусто | vgd.js:286 — текст Error (служебное)<br>не переводится (служебное)<br>GraphQL вернул 0 элементов плейлиста; исключение ловится `catch {}` на vgd.js:291 |
| spicetify.dev.console.table | VGD: выбрана таблица | VGD: выбрана таблица | vgd.js:624, 626 — console.info (служебное)<br>не переводится (служебное)<br>Лог выбора таблицы треклиста в collectDomTracks; ключ объекта в той же строке — «первыйТрек» (vgd.js:626) |
| spicetify.dev.console.list | VGD: собран список | VGD: собран список | vgd.js:700 — console.info (служебное)<br>не переводится (служебное)<br>Лог итогового списка в completeList; ключ объекта в той же строке — «итого» |
| spicetify.dev.regex.recommendations | рекомендации | рекомендации | vgd.js:594 — regex (служебное)<br>не переводится (служебное)<br>Поиск заголовков рекомендаций на странице плейлиста: `/^\s*(рекомендации\|recommended)/i` (сравнение с локализованным заголовком Spotify) |
| spicetify.dev.regex.library | медиатек, сохранить | медиатек, сохранить | vgd.js:719 — regex (служебное)<br>не переводится (служебное)<br>Поиск кнопки «добавить в медиатеку/сохранить» по aria-label: `/медиатек\|library\|сохранить\|save/i` — чтобы поставить свою кнопку рядом |

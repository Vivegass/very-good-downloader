## VGD 2.4.3 — история больших загрузок и контроль результатов

**Windows**

- В карточке коллекции теперь видно, сколько позиций обработано, успешно получено, осталось и не скачано. Если часть позиций не получена, итог обозначается как частичный, а не как успешное завершение всей коллекции.
- В истории коллекций можно открыть построчный результат, искать по названию или источнику, фильтровать состояния и экспортировать список неполученных позиций в JSON. История сохраняется между запусками; одновременные задания для одной коллекции не должны перезаписывать один и тот же журнал.
- Повторить можно только недостающие позиции. При повторном добавлении той же ссылки с отключённой повторной загрузкой ранее подтверждённые файлы проверяются по SHA-256 и пропускаются. Старые или изменённые файлы без надёжного подтверждения получают статус «проверить файл»: они не засчитываются как успешные и не скачиваются повторно автоматически. Существующие файлы не перезаписываются при совпадении имени.
- В настройках появились ссылка на официальное расширение и раздел credits.

**Расширение 1.14.0**

- По нажатию на иконку открывается popup с явной кнопкой отправки в VGD и состоянием заявки. Проверенные счётчики показываются только для подтверждённой живой заявки; если состояние недоступно, расширение сообщает об этом, а не подставляет чужой или устаревший результат. После перезапуска VGD старый билет не привязывается к новой заявке.
- Панель «Медиа на странице» позволяет просматривать и выбирать видимые ссылки, которые пользователь вправе сохранять и которые доступны без входа или защиты. Можно отфильтровать результаты и скопировать выбранные ссылки. Это пока **копирование ссылок**, без их отправки в очередь, автоматического скачивания и перехвата скрытых потоков. Неизвестные свойства не угадываются.

**Проверка релиза.** На синтетических данных прошли 23 теста ядра, 21 IPC-тест, 5 целевых Desktop-тестов, 55 JS-проверок, 33 проверки в Chromium и 17 сквозных проверок в изолированной тестовой сборке VGD. Windows-пакеты собраны и проверены по составу и контрольным суммам; установленная финальная Windows-сборка целиком не тестировалась. Подписанный Android APK проверен по версии, ABI и сертификату, но не устанавливался для функционального теста. В Firefox 162.0.2 проверены установка подписанного расширения, фоновое подключение и открытие popup; отправка заявки и сканирование медиа в этом браузере не проверены. Сценарии с реальными внешними музыкальными сервисами не запускались.

[Установщик Windows](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/VeryGoodDownloader-Setup-2.4.3.exe) · [Portable ZIP](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/VeryGoodDownloader-2.4.3-portable.zip) · [Android ARM64](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/VeryGoodDownloader-android-2.4.3-arm64.apk) · [MCP](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/vgd-mcp-2.4.3.mcpb) · [Firefox XPI](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/very-good-downloader-1.14.0.xpi)

## English

**Windows**

- A collection card now shows processed, successful, pending, and missing items. Incomplete collections are marked partial rather than fully successful.
- Collection history includes per-item results, title/source search, status filters, and JSON export for missing items. History persists between launches; concurrent jobs for the same collection are prevented from overwriting its journal.
- Retry missing items only. When the same link is added again with re-download disabled, previously confirmed files are checked against their SHA-256 and skipped. Old or modified files without reliable confirmation are marked for review: they are not counted as successful or automatically downloaded again. Existing files are not overwritten on a name collision.
- Settings now include a link to the official browser extension and credits.

**Browser extension 1.14.0**

- Clicking the toolbar icon opens a popup with an explicit Send to VGD button and request status. Verified counters are displayed only for a confirmed live request; otherwise the popup reports unavailable details instead of showing an unrelated or stale result. A ticket from before a VGD restart cannot be associated with a new request.
- The Media on page panel lists visible links the user confirms they are authorized to save and that are available without sign-in or protection. Filter and copy selected links. This is **copy only**: no queue submission, automatic download, or hidden-stream interception. Unknown properties are not guessed.

**Release verification.** Using synthetic data, 23 core tests, 21 IPC tests, 5 targeted Desktop tests, 55 JS checks, 33 Chromium checks and 17 end-to-end checks in an isolated VGD test build passed. Windows packages were built and checked for contents and checksums; the full installed release Windows GUI was not tested. The signed Android APK was checked for version, ABI, and signing certificate continuity, but not installed for functional testing. On Firefox 162.0.2, permanent installation of the signed extension, background connection, and opening the popup were verified; sending requests and scanning media in Firefox were not verified. No live external music-service scenarios were run.

[Windows installer](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/VeryGoodDownloader-Setup-2.4.3.exe) · [Portable ZIP](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/VeryGoodDownloader-2.4.3-portable.zip) · [Android ARM64](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/VeryGoodDownloader-android-2.4.3-arm64.apk) · [MCP](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/vgd-mcp-2.4.3.mcpb) · [Firefox XPI](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.3/very-good-downloader-1.14.0.xpi)

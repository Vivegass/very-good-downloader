## VGD 2.4.0 · Поиск и загрузки через ИИ-ассистента

> Найди на YouTube Big Buck Bunny от Blender Foundation. Покажи варианты, дождись моего выбора и сохрани видео в MP4 480p.

Теперь такой запрос можно дать ИИ-клиенту с поддержкой **MCP**. На Windows ассистент получает 14 инструментов, а VGD скачивает файлы в привычную папку. Подключение локальное, через stdio. Самому VGD ключ ИИ-сервиса не нужен.

### Как подключить MCP

1. [Установите VGD для Windows](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.0/VeryGoodDownloader-Setup-2.4.0.exe) или распакуйте [portable ZIP](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.0/VeryGoodDownloader-2.4.0-portable.zip).
2. В настройках найдите **mcp** на вкладке аккаунтов. Включите **локальный mcp** и **поиск**.
3. Нажмите **копировать** и добавьте конфигурацию в клиент. Для Codex укажите путь к `vgd-mcp.exe` в TOML. [Примеры JSON и TOML](https://github.com/Vivegass/very-good-downloader/blob/v2.4.0/docs/MCP.md).
4. Проверьте поиск. Когда будете готовы, включите **загрузки** и оставьте VGD запущенным.

### Что можно поручить ассистенту

| Задача | Возможности |
|---|---|
| Видео | Найти ролик на YouTube, проверить форматы, выбрать разрешение или извлечь аудио |
| Музыка | Найти трек, альбом или дискографию в Deezer и передать выбор музыкальному движку VGD |
| Очередь | Добавить до 20 ссылок за запрос, проверить прогресс, отменить или повторить задание |
| История | Посмотреть завершённые задания текущего сеанса до очистки очереди |

Доступ по умолчанию выключен. Разрешения общие для всех подключённых клиентов. Для альбомов, дискографий и пакетов из нескольких ссылок по умолчанию требуется подтверждение.

**Дополнительные файлы** · [MCPB](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.0/vgd-mcp-2.4.0.mcpb) подходит для клиентов с импортом расширений. Он требует установленного или распакованного VGD, при ручной настройке не нужен. [Android ARM64](https://github.com/Vivegass/very-good-downloader/releases/download/v2.4.0/VeryGoodDownloader-android-2.4.0-arm64.apk) обновлён до общей версии. Сервер MCP работает на Windows. Для каждого файла приложена сумма SHA-256.

---

## English

**Windows now includes a local MCP server with 14 tools.** Search YouTube and the Deezer catalog, inspect formats, extract audio, queue up to 20 links at a time, and check progress or retry failed jobs. VGD handles downloads using your existing desktop setup.

1. Install the Windows build or extract the portable ZIP. Search for **mcp** under **Settings → Accounts**.
2. Enable **local MCP** and **search**. Copy the client configuration or point your stdio client at `vgd-mcp.exe`. [Setup guide for Codex, JSON clients and MCPB](https://github.com/Vivegass/very-good-downloader/blob/v2.4.0/docs/MCP.md#english).
3. Try “Find Monkeys Spinning Monkeys by Kevin MacLeod and show me the matching tracks.” Enable **downloads** when ready and keep VGD open for queue operations.

Permissions are off by default and shared across connected clients. Albums, discographies and multi-link batches prompt by default. History covers retained jobs from the current session. The optional MCPB extension requires VGD for Windows. The signed Android ARM64 build shares this version number. MCP hosting is Windows-only.

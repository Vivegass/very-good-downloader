# VGD MCP для Windows

1. Запустите обновлённый VGD. В настройках найдите `mcp` на вкладке аккаунтов.
2. Включите «локальный mcp» и нужные разрешения. Для первого знакомства достаточно «поиск». Чтобы ставить задания, включите «загрузки».
3. Нажмите «копировать» у настроек клиента. Добавьте запись `vgd` в список MCP-серверов приложения с поддержкой stdio. Если клиент запрашивает путь к программе, укажите соседний с VGD файл `vgd-mcp.exe` без аргументов. Перезапустите подключение.
4. Попросите ИИ «найди три ролика NASA о Луне и покажи длительность». Затем выберите один и попросите добавить в очередь в 1080p.

### Выберите один способ подключения

**Клиенты с JSON**. Вставьте запись `vgd` в существующий объект `mcpServers`, сохранив другие серверы. Для [Cursor](https://cursor.com/docs/context/mcp) файл общих настроек находится в `%USERPROFILE%\.cursor\mcp.json`. Если VGD установлен в другой папке, используйте путь из кнопки «копировать».

```json
{"mcpServers":{"vgd":{"command":"C:\\Program Files\\Very Good Downloader\\vgd-mcp.exe"}}}
```

**[Codex](https://developers.openai.com/codex/mcp/)**. Откройте `%USERPROFILE%\.codex\config.toml`, добавьте секцию ниже и укажите фактический путь из своей установки. В строке TOML с одинарными кавычками обратные слеши не удваиваются.

```toml
[mcp_servers.vgd]
command = 'C:\Program Files\Very Good Downloader\vgd-mcp.exe'
```

| Разрешение | Инструменты | Что передавать |
|---|---|---|
| Поиск | `search_video`, `search_music` | `query`, до 20 результатов в каждой категории через `limit` |
| Поиск | `get_media_info`, `get_artist`, `get_album` | HTTPS-ссылка YouTube в `url` или числовой `id` из каталога Deezer |
| Загрузки | `download_video`, `download_audio` | `url` одного ролика YouTube. Для видео `quality` ограничивает высоту, `format: mp4` включает конвертацию H.264. Для аудио доступны auto, mp3, opus, flac. VGD не превращает lossy в фиктивный lossless |
| Загрузки | `download_music` | `url` трека, альбома или исполнителя из поиска. Пресеты `medium`, `high`, `hi_res`. Звук подбирает VGD |
| Загрузки | `download_batch` | `kind` video, audio или music и массив `urls` из 1–20 ссылок одного типа. Параметры общие для пакета |
| Загрузки, управление или история | `get_status` | Один `id` из ответа `ids` либо списка заданий |
| Управление | `get_queue`, `cancel_download`, `retry_download` | Список активных заданий или `id`. Для повтора также нужны загрузки |
| История | `get_history` | Завершённые карточки текущего сеанса до очистки. У обоих списков есть `offset` и `limit` до 100 |

Поиск работает отдельно от окна. Для очереди и истории оставьте VGD запущенным. Идентификаторы действуют до перезапуска VGD. После таймаута проверьте очередь перед повторной отправкой. Автоматического устранения повторных вызовов между запросами нет.

Разрешения из локального файла `%APPDATA%\VeryGoodDownloader\mcp.json` общие для всех подключённых клиентов. Файл содержит служебный ключ, его не нужно передавать ИИ. Список инструментов виден всегда. При выключенных правах вызовы возвращают `mcp_disabled` или `permission_denied`. По умолчанию MCP-клиент VGD запрашивает подтверждение для нескольких ссылок, альбома и дискографии. Ссылка на исполнителя может добавить все его релизы. Отдельные последовательные вызовы для одиночных треков подтверждения не требуют.

## Установка из MCPB

Если клиент поддерживает локальные расширения MCPB, скачайте файл `vgd-mcp-<версия>.mcpb` со [страницы релизов](https://github.com/Vivegass/very-good-downloader/releases/latest) и импортируйте его в клиент. Для этого варианта не добавляйте второй сервер через JSON или TOML. На компьютере должен быть VGD для Windows той же версии. Расширение содержит сервер и yt-dlp. При обновлении VGD импортируйте свежий пакет.

### Проверка

Попросите клиента вызвать `search_video` с запросом `Big Buck Bunny Blender Foundation`. С разрешением на загрузки можно попросить сохранить выбранный ролик в MP4 480p и проверить `get_status` до состояния `done`. При `start_vgd_desktop` запустите VGD. При `mcp_disabled` проверьте главный переключатель. При `permission_denied` проверьте право на конкретное действие.

## English

Run the updated Windows desktop app. Search settings for **mcp** under Accounts. Enable local MCP and search, then enable downloads if desired. Copy the client configuration or select the adjacent `vgd-mcp.exe` as a local stdio command with no arguments. See the JSON and TOML examples above. Keep VGD running for queue operations. Permissions apply to all connected clients. Batch, album and artist downloads prompt by default. Job IDs and retained history last for the current desktop session. Never share the profile's `mcp.json`.

### Choose one setup method

- **[Codex](https://developers.openai.com/codex/mcp/)** — add the TOML block above to `%USERPROFILE%\.codex\config.toml`. Replace the example path with the actual location of `vgd-mcp.exe`.
- **[Cursor](https://cursor.com/docs/context/mcp) and other JSON clients** — merge the copied `vgd` entry into `mcpServers`. Cursor uses `%USERPROFILE%\.cursor\mcp.json` for user-level settings.
- **MCPB clients** — download `vgd-mcp-<version>.mcpb` from [Releases](https://github.com/Vivegass/very-good-downloader/releases/latest) and import it as a desktop extension. Install the matching Windows app as well. The extension includes the stdio server and yt-dlp. Import a fresh bundle when you update VGD.

Reconnect your client. Try “Find three Big Buck Bunny videos on YouTube. Show their durations and wait for me to pick one.” Then enable downloads and try “Save the selected video as a 480p MP4. Check its status until done.”

| Permission | Tools |
|---|---|
| Search | `search_video`, `search_music`, `get_media_info`, `get_artist`, `get_album` |
| Downloads | `download_video`, `download_audio`, `download_music`, `download_batch` |
| Queue control | `get_queue`, `cancel_download`, `retry_download` (retry also requires downloads) |
| Session history | `get_history` |
| Downloads, queue control or history | `get_status` |

If you see `mcp_disabled`, enable local MCP. For `permission_denied`, check the corresponding permission. For `start_vgd_desktop`, open VGD. An artist URL queues a discography. Confirm the scope before approving it.

## Для разработки

Переиспользуем `core/src/catalog.rs` (`search`, `artist`), `music::resolve`, ограниченный по времени процесс из `downloader/preview.rs`, `desktop/src/ipc.rs` и `queue::Queue`. Регистрация инструментов и stdio находятся в `desktop/src/bin/vgd-mcp.rs`. Команды очереди и проверка прав находятся в `desktop/src/mcp.rs`. Для будущего подключения Player можно добавить отдельный набор инструментов и обработчик со своими разрешениями и профилем. Сейчас VGD не запускает Player и не читает его данные.

Из каталога `rust` выполните `cargo build -p vgd --bins` и `cargo test -p vgd -p vgd-core -- mcp_ music_preview_ ipc::tests::tickets_and_show catalog::tests`. Сквозной тест использует временный профиль, случайный локальный порт и недоступный загрузчик, чтобы проверить очередь без скачивания.

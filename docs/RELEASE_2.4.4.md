## VGD 2.4.4 — повторные загрузки и обработка ограничений Telegram

### Русский

- **Повторная загрузка без лишних копий.** Если та же задача уже сохранила трек, а при повторе уточнилась длительность или другие допустимые метаданные, VGD проверяет и переиспользует сохранённый результат. При несовпадении ожидаемого файла просит проверить результат вместо создания очередной копии с индексом в имени. Другие версии трека, источники и явно выбранная повторная загрузка остаются отдельными случаями.
- **Telegram и DeezLoad.** Известный срок ограничения, неизвестный срок и ситуация, когда результат отправленного запроса не подтверждён, теперь различаются. При ограничении запросы останавливаются, выполненная часть коллекции сохраняется. Состояние ограниченных запросов восстанавливается после перезапуска; неопределённые ответы требуют проверки, прежде чем продолжать. Исправлена классификация ошибки при проверке качества FLAC в конце отведённого времени. Это не обход ограничений Telegram.
- **Очередь и статусы.** Уточнены сообщения в Windows, Android, CLI и расширении браузера 1.14.1. Отложенная заявка не считается успешно завершённой или отсутствующей. Системное возобновление на Android учитывает активное ограничение, а явная отмена пользователем остаётся отменой.
- **Проверка источников.** Исправлены отдельные ошибки постраничного чтения Spotify и повторов HTTP 429. Неподтверждённые публичные Hi-Res-шлюзы отключены до сетевого обращения; прежние настройки сохранены. Доступность внешних сервисов зависит от их текущего состояния.

**Проверка.** На текущей Windows прошли 715 автоматических Rust-тестов (0 ошибок, 12 пропущено), включая 32 целевые регрессии в отдельном коротком тестовом профиле. Проверены синтетические сценарии расширения и локализация Android. Сценарий с нестандартно длинными путями выявил ограничение Windows при перемещении файла; тот же набор тестов прошёл без изменений кода в коротком профиле. Это не проверка реальных аккаунтов и всех внешних источников, установки, нативного интерфейса или поведения APK на устройстве.

---

## VGD 2.4.4 — safer retries and Telegram rate-limit handling

### English

- **Retry without redundant copies.** If the same admitted job already saved a track and an eligible metadata correction changes its duration or similar fields on retry, VGD verifies and reuses the saved result. Mismatches require review instead of creating another numbered copy. Distinct track versions, sources and explicitly requested re-downloads retain separate semantics.
- **Telegram and DeezLoad.** Known waits, unknown waits and requests with an unconfirmed outcome now have distinct states. Requests stop when a restriction applies, preserving completed collection items. Holds are restored after restart; uncertain outcomes require review before continuing. Fixed error classification when an optional FLAC-quality probe reaches its deadline. This does not bypass Telegram's limits.
- **Queue and status.** Clearer messages in Windows, Android, the CLI and browser extension 1.14.1. Deferred jobs are neither successful nor missing items. Android system resume respects an active hold, while explicit user cancellation remains cancellation.
- **Source audit.** Fixed selected Spotify pagination and HTTP 429 retry issues. Unverified public Hi-Res gateways are disabled before network requests, while existing settings are retained. External service availability depends on their current state.

**Verification.** On the current Windows system, 715 automated Rust tests passed (0 failed, 12 ignored), including 32 targeted regressions using a separate short-path test profile. Synthetic browser extension cases and Android localization checks also passed. A very deeply nested test path exposed an existing Windows file-promotion limitation; the same tests passed with unchanged code and a short profile. This verification does not establish live-account/provider availability, installer behavior, native GUI acceptance or on-device APK behavior.

### Русский

**После обновления:** если вы отправляете ссылки с телефона на ПК, обновите оба устройства и заново отсканируйте QR-код на экране ПК. Старые подключения по HTTP больше не поддерживаются.

- **Android и Windows.** Отправка на ПК теперь использует HTTPS с проверкой сертификата. Исправлен холодный запуск через «Поделиться». Если ПК не подтвердил приём ссылки, приложение предложит выбрать, скачивать ли файл на телефоне.
- **Загрузки.** Исправлены докачка BitTorrent и конфликты имён. При неудачной загрузке исходный файл сохраняется. Очередь лучше обрабатывает паузу, отмену и восстановление после перезапуска.
- **Музыка.** История подписок не зависит от наличия файлов. Ручная загрузка плейлиста из CLI работает и после `vgd sync`. При истечении токена Яндекса может потребоваться повторный вход.
- **Сеть и браузер.** Режим Direct больше не ждёт недоступный системный прокси. Расширение сохраняет ожидающие отправки ссылки до подтверждения приложения.

### English

**After updating:** if you send links from your phone to your PC, update both devices and scan the QR code on the PC again. Legacy HTTP pairing is no longer supported.

- **Android and Windows.** Sending links to a PC now uses HTTPS with certificate pinning. Sharing works after a cold start. If the PC does not confirm receipt, you choose whether to download locally.
- **Downloads.** Fixed BitTorrent resume and filename collisions. Failed replacements preserve the original file. Improved queue handling for pause, cancellation and restart recovery.
- **Music.** Subscription history survives file removal. Manual CLI playlist downloads work after `vgd sync`. Expired Yandex tokens may require signing in again.
- **Network and browser.** Direct mode no longer waits for an unavailable system proxy. The browser extension keeps pending links until the app acknowledges them.

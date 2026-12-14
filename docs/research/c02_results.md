# C02 — вывод GD Studio и сохранение NetEase

**Статус C02: PASS.** База: `main` / `78c5f19` / VGD `2.3.1`. Работа выполнена в исходном дереве без коммитов и публикации. Изменения C02: 18 отслеживаемых файлов (+1409/−752) и этот отчёт; учтены ядро, интерфейсы Windows и Android с UniFFI, README, архитектура и словари. Список и порядок 17 ключей `accounts::SOURCES`, версия, манифесты, `Cargo.lock` и архив C01 совпадают с базой.

## Поведение NetEase

| `MUSIC_U` | Пользовательский пул | Аудио при разрешённом lossless |
|---|---|---|
| Нет | Нет | Пропуск до попытки, без сети и записи. |
| Да | Нет | Только официальный API. |
| Нет | Да | Прямой поиск ID, затем шлюзы Meting/NCMA. |
| Да | Да | Сначала пул; если не получилось — официальный API в оставшееся время. |

Готовность определяется наличием настройки и не зависит от cooldown, галочки или формата. В lossy NetEase не загружает аудио. Настроенные маршруты проверяют FLAC; дальнейшие FFT/FP по-прежнему управляются настройками проверки. Прямой поиск метаданных сохранён. Когда нужны тексты и LRCLIB не дал результата, NetEase ищет ID, проверяет настроенные шлюзы и при необходимости один раз запрашивает официальный `.lrc`, в том числе анонимно.

## Приёмка этапов

Все приведённые ниже целевые Rust-фильтры выполнялись через `cargo test --locked --manifest-path rust/Cargo.toml -p vgd-core`; `p2p` означает дополнительно `--features p2p`.

| Этап | Изменение и проверка |
|---|---|
| C02.0 | Исходные `netease` 28/28, `bench_integrity_` 9/9; `accounts::tests` с `p2p` 14/14; фильтр `downloader::music_dl::tests` перечислил 39 тестов. Базовые сборки тестов: 399 тестов без `p2p`, 517 с `p2p`. |
| C02.1 | Единая конфигурационная готовность, ранний пропуск, проверка эффективного формата задачи, включая Hi-Res, и общая сводка. `c02_ready_` 3/3, `accounts::tests` 14/14 (с `p2p` 15/15), `netease` 29/29, `downloader::music_dl::tests` 40/40. Один исходный cooldown-тест был нестабилен в промежуточном прогоне; повтор прошёл. |
| C02.2 | Удалены GD/JOOX из аудио и LRC. Локальные проверки покрывают порядок маршрутов, промахи и сетевые ошибки, отмену, сохранение прежнего файла до успешной замены, переключение на официальный API и запрет редиректа в cookie-запросе. `c02_route_` 3/3, `netease_gw::tests` 22/22, `mp3_substitution_is_refused` 1/1, общий фильтр `failover_skips_cooled_endpoints` 2/2. Шесть GD-тестов сняты вместе с протоколом; гарантии поиска, формата, порядка попыток и таймаута перенесены в тесты действующих маршрутов. |
| C02.3 | Сняты общий GD-breaker и исключение домена из прокси. Список остальных прямых доменов зафиксирован; два снятых GD-теста заменены проверками действующего cooldown шлюзов. `pool_breaker::tests` 9/9, `net::tests` 7/7, `netease_and_zvuk_tokens_default_empty_and_load`, `cooldown_grows_exponentially` и точный NetEase-фильтр `failover_skips_cooled_endpoints` — по 1/1. |
| C02.4 | `c02_bench_` 3/3, `bench_integrity_` 9/9, `bench::tests` 17/17; с `p2p` первые два фильтра дали 3/3 и 9/9. Telegram и общий лимитер сохранены. |
| C02.5 | `cargo check --locked --manifest-path rust/Cargo.toml -p vgd --bin vgd-gui` и `c02_ready_` (3/3) прошли. Состояния RU/EN и размещение на ширине 560 px проверены по коду. Визуальный запуск Desktop не выполнялся. |
| C02.6 | `c02_ready_` 3/3; `cargo check --locked --manifest-path rust/Cargo.toml -p vgd-android` и проверка arm64 NDK прошли. `.\gradlew.bat :app:compileDebugKotlin :app:testDebugUnitTest` из `android/`, JDK 21.0.11, SDK 36, NDK `28.2.13676358`: exit 0, 90 тестов (54 прошли, 36 пропущены, 0 ошибок/сбоев). В сгенерированном `vgd.kt` присутствует `ReadinessInfo.netease`; `libvgd.so` для arm64 пересобрана. Приложение на устройстве не запускалось. |
| C02.7 | Обновлены обе README, `ARCHITECTURE.md` и актуальные инвентаризации локализации. JSON словаря разбирается; пары Android NetEase сверены с Kotlin. |

## C02.8 — финальная регрессия

| Команда | Результат |
|---|---|
| `cargo test --locked --manifest-path rust/Cargo.toml -p vgd-core` | Exit 0: 395 passed, 5 ignored, 0 failed; doctest 1/1. |
| `cargo test --locked --manifest-path rust/Cargo.toml -p vgd-core --features p2p` | Exit 0: 509 passed, 9 ignored, 0 failed; doctest 1/1. |
| `cargo check --locked --manifest-path rust/Cargo.toml -p vgd` | Exit 0. |
| `cargo check --locked --manifest-path rust/Cargo.toml -p vgd-android` | Exit 0 на C02.6; входы Rust-моста после проверки не менялись. |
| `cargo ndk -t arm64-v8a check --locked --profile android --manifest-path Cargo.toml -p vgd-core -p vgd-android` из `rust/` | Exit 0. |
| `cargo build --locked --manifest-path rust/Cargo.toml -p vgd --bin vgd --bin vgd-gui` | Exit 0. |
| `git diff --check`, разбор JSON словаря, проверка версии, файлов архива, реестра и `git status --short --untracked-files=all` | Проверены; ошибок diff или JSON нет. |

Число тестов ядра выросло на один в каждой сборке: добавлено по три теста готовности, маршрутов и бенчмарка (+9), удалено шесть тестов старого GD-протокола и два теста снятого GD-breaker (−8). Отдельно учтены существующие ignored Rust и skipped Android; ручных live-загрузок с пользовательской cookie и запусков UI на устройстве не было.

**Smoke CLI.** В отдельном процессе с временными `APPDATA`/`LOCALAPPDATA`, без `VGD_NETEASE_GATEWAYS` и без cookie, использован локальный список `docs/research/c01/smoke.json`. Аргумент списка передан в штатной форме `vgdlist:<абсолютный путь>`; голый путь был бы текстовым запросом CLI. Команда `vgd.exe bench "<vgdlist:…>" --sources netease --format flac --limit 3 --out "<новая папка>" --no-resume` дала exit 0. Загружено три позиции из локального списка, `bench_raw.jsonl` содержит одну служебную запись `track_idx=0`, `inactive_unconfigured`; суммарно 0 аудиопопыток, RTT отсутствует, эталон не строился. JSON и Markdown содержат запись об отключённом источнике. Повтор с `--resume` дал exit 0 и не изменил raw; повтор с `--no-resume` дал exit 2, хеши всех файлов вывода совпали.

**Поиск в исходниках и бинарниках.** В актуальном Rust, Android и словарях ноль совпадений по GD Studio, снятым GD-символам, JOOX, адресу BugPK и `VGD_BENCH_NETEASE`. Поиск встроенных адресов и переключателей через `rg -a -i -l` также не нашёл совпадений в свежих `rust/target/debug/vgd.exe`, `rust/target/debug/vgd-gui.exe` и `android/app/build/rustJniLibs/arm64-v8a/libvgd.so`.

## Архив C01 и откат

При подготовке 2.3.2 локальную базу `78c5f19` перенесли на обновлённую историю `origin/main`. В опубликованной истории ей соответствует `35eb94d`; различаются только два скриншота.

Для воспроизведения C01.R1 исходной точкой служит отдельно распакованный `git archive 35eb94d`, а не рабочая копия C02. Скрипт `docs/research/build_netease_pilot.ps1` следует брать из распакованного архива: он копирует исходники относительно собственного пути. Пилот для приёмки C02 не запускался.

Дополнительный `git apply --check --no-index --ignore-space-change` на распакованной базе завершился с exit 128: `corrupt patch ... netease-c01-r1.patch:523`, где контекстная пустая строка уже в `78c5f19` лишена префикса. `--recount` эту ошибку также не устранил. Файлы архива сохранены побайтно; запуск исторического скрипта не подтверждён.

Откат C02 — отдельное согласованное обратное изменение относительно `78c5f19`, с сохранением C00.B и пользовательских правок. При проверке обнаружен отдельный diff только форматирования в `rust/core/src/downloader/source_ledger.rs`; он не входит в C02 и оставлен в рабочем дереве. Исходный файл контракта остаётся неотслеживаемым.

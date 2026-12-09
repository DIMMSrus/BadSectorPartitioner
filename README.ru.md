# BadSector Partitioner

Сканер поверхности жёсткого диска, который **размечает диск в обход битых секторов** — CLI + GUI на Rust, объединяющий алгоритмы GNU ddrescue, Victoria HDD/SSD, Partition Bad Disk и DiskGenius.

> ⚠️ **Сначала бэкап!** Запись таблицы разделов стирает существующую. Никогда не запускай на системном диске.

**[English version →](README.md)**

📖 **Руководство пользователя:** [docs/MANUAL.ru.md](docs/MANUAL.ru.md) · [User manual (EN)](docs/MANUAL.md)

## Скачать

Готовая сборка для Windows: **[Releases](../../releases)** — `BadSectorPartitioner-<версия>.exe` (портативная, без установщика). Внутри уже зашиты `smartctl` и его DLL — больше ничего ставить не нужно.

## GUI (основной способ)

Запусти от имени администратора (если прав нет — программа покажет кнопку), дальше:

1. **Шаг 1. Диски** — выбери диск, оцени состояние (S.M.A.R.T. / экспресс-диагностика), посмотри полосу разметки.
2. **Шаг 2. Сканирование** — найди битые сектора (продолжение с чекпоинта — автоматически), смотри карту поверхности и список битых зон.
3. **Шаг 3. План разметки** — разметка строится автоматически в обход битых зон; слайдерами подстрой запас/минимальный размер, проверь предпросмотр GPT/MBR.
4. **Шаг 4. Применение** — включи галочку бэкапа, напиши **ДА**, нажми «Применить». Программа запишет таблицу и (по желанию) отформатирует новые разделы.

Интерфейс доступен на **русском и английском** (переключатель в сайдбаре, выбор сохраняется в `settings.json`; по умолчанию — язык системы).

## Скриншоты

| Шаг 1 — диски и S.M.A.R.T. | Шаг 2 — сканирование поверхности |
|---|---|
| ![Шаг 1](docs/screenshot_step1_ru.png) | ![Шаг 2](docs/screenshot_step2_ru.png) |
| **Шаг 3 — план разметки** | |
| ![Шаг 3](docs/screenshot_step3_ru.png) | |


## CLI (для продвинутых)

Сканер битых секторов + автоматическая разбивка диска **в обход** битых зон. Написан на **Rust** для скорости: быстрый проход большими чанками, посекторный fallback только там, где ошибка.

### 1. Посмотреть диски
```bash
./badsector-partitioner list
```

### 2. SMART-триаж (нужен smartctl)
```bash
sudo ./badsector-partitioner smart --disk /dev/sdb
```
Если `Pending (C5) > 0` — сначала сделай Refresh/Remap, потом сканируй.

### 3. Сканирование (безопасный режим Ignore)
```bash
# Linux, сырой диск (нужен root):
sudo ./badsector-partitioner scan --disk /dev/sdb --sector-size 512 --output scan.json

# Windows, сырой диск (запуск от Администратора):
badsector-partitioner.exe scan --disk \\.\PhysicalDrive1 --sector-size 512 --output scan.json

# Тест на образе файла (без root, для проверки логики):
./badsector-partitioner scan --disk test.img --simulate-bad "204800-204820,300000-300010" --output scan.json
```

Опции скана:
- `--chunk-mib 4` — размер быстрого чанка
- `--slow-ms 50` — порог медленного сектора
- `--action ignore|refresh|erase` — `refresh`/`erase` **пишут на диск** (как Victoria), только после бэкапа!
- `--resume` — продолжить с места остановки

### 4. План разбивки
```bash
./badsector-partitioner plan --scan scan.json --margin-mib 16 --min-partition-mib 100 --output plan.json
```

### 5. Применение (стирает таблицу разделов!)
```bash
# Сначала dry-run — посмотреть parted/diskpart скрипты:
./badsector-partitioner apply --plan plan.json --disk /dev/sdb --dry-run

# Реально (диск должен быть отмонтирован!):
sudo ./badsector-partitioner apply --plan plan.json --disk /dev/sdb --yes-i-know
```

После apply создай файловые системы:
```bash
sudo mkfs.ext4 /dev/sdb1
sudo mkfs.ext4 /dev/sdb2
# ...
```
В Windows: «Управление дисками» → отформатировать разделы (НЕ «Инициализировать диск»!).

## Что внутри (алгоритмы из современных утилит)

| Утилита | Что заимствовано |
|---|---|
| **GNU ddrescue** | Быстрый проход большими блоками → trimming/scraping посекторно → mapfile для resume. Каждый сектор пробуется минимальное число раз, чтобы не добить умирающий диск. |
| **Victoria HDD/SSD** | Карта Good / Slow / Bad по времени отклика. Действия: `Ignore` (только карта), `Refresh` (переписать те же данные), `Erase` (нули → remap в резерв). |
| **Partition Bad Disk (PBD)** | Сама идея: сканировать → изолировать битые сектора разбивкой → GPT/MBR. Сохранение результатов скана. |
| **DiskGenius** | Метод «создать раздел на битом участке и спрятать его» + отчёт скана. |
| **smartmontools / CrystalDiskInfo** | SMART-триаж перед сканом: `05 Reallocated`, `C5 Pending`, `C6 Uncorrectable`. |
| **badblocks** | Идея деструктивного теста паттернами (у нас — режим `Erase`). |

### Как работает сканер
1. Читает диск чанками по 4 МиБ (настраивается). Хорошие чанки — на полной скорости.
2. Если чанк не прочитался — внутри него идёт посекторно, каждый сектор меряется по времени.
3. Классификация: `Good` / `Slow` (>50 мс) / `Bad` (ошибка чтения).
4. Прогресс каждые 64 чанка пишется в чекпоинт — можно прервать и продолжить с `--resume`.

### Как работает планировщик
1. Битые сектора группируются в диапазоны.
2. Каждый диапазон расширяется на **запас 16 МиБ** в обе стороны (соседи тоже деградируют).
3. Границы выравниваются на **1 МиБ** (стандарт GPT/4K).
4. Разделы создаются только в здоровых промежутках. Битые зоны остаются **неразмеченными** — файловая система туда никогда не полезет.
5. Если битых зон >20 или секторов >1000 — честное предупреждение: диск умирает, разбивка временная.

### Запись GPT
Встроенный writer на чистом Rust (без parted/sgdisk): Protective MBR + GPT Header + 128 записей + резервная копия в конце диска. CRC32 как в спецификации. Записанная таблица перечитывается обратно — успех без проверки не засчитывается.

## Сборка

```bash
# Нужен Rust: https://rustup.rs
cargo build --release
# Бинарь: ./target/release/badsector-partitioner
```

GUI (хост Linux, цель Windows):
```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --features gui --target x86_64-pc-windows-gnu
# Бинарь: ./target/x86_64-pc-windows-gnu/release/badsector-gui.exe
```

## Ограничения (честно)

- Таймаут на зависший сектор зависит от ОС/драйвера (как у всех утилит без SCSI PASS THROUGH). На очень умирающих дисках используй ddrescue для образа.
- Windows: нужен запуск от Администратора, путь `\\.\PhysicalDriveX`.
- Разбивка **не лечит** диск. Если битые сектора растут — диск умирает, используй только для неважных данных.
- SSD: метод не нужен — у SSD свой контроллер и TRIM. Этот инструмент для HDD.

## Структура проекта

```
src/
  main.rs       — CLI (clap)
  lib.rs        — корни модулей
  disk.rs       — сырой доступ: файл-образ / /dev/sdX / PhysicalDrive
  scanner.rs    — ddrescue+Victoria сканер
  planner.rs    — PBD/DiskGenius изоляция разбивкой (предупреждения RU/EN)
  partition.rs  — writer GPT/MBR + генераторы parted/diskpart скриптов
  smart.rs      — SMART-триаж через smartctl (атрибуты RU/EN по ID)
  wininfo.rs    — диски, тома, данные полосы разметки (типы разделов RU/EN)
  i18n.rs       — типизированный словарь RU/EN, settings.json, язык системы
  vendor_bin.rs — зашитый бандл smartctl (распаковывается рядом с exe)
  gui/          — eframe/egui GUI (mod.rs экраны, widgets.rs, theme.rs)
vendor/         — smartctl.exe + Cygwin DLL (бандл), app.ico
assets/         — шрифты Inter (зашиты в GUI)
```

## Лицензия и авторы

Проект распространяется под лицензией **[MIT](LICENSE)**. Сторонние компоненты сохраняют свои лицензии:

Сторонние компоненты в составе сборки:
- **smartmontools 7.4** (`smartctl.exe` + Cygwin DLL) — GNU GPL v2+ (`GPL-2.0-or-later`), © команда smartmontools. Исходники: <https://www.smartmontools.org/>; текст лицензии — [COPYING.smartmontools](COPYING.smartmontools). Бинарники — неизменённые официальные сборки; закреплённые SHA-256 и скрипт сверки
  целостности (`scripts/check_vendor.ps1`, гоняется и в CI) — в [docs/VENDOR.md](docs/VENDOR.md).
- Шрифты **Inter** — SIL Open Font License 1.1, © The Inter Project Authors.
  <https://rsms.me/inter/>; текст лицензии — [assets/OFL.txt](assets/OFL.txt).

Политика безопасности: [SECURITY.md](SECURITY.md). История изменений: [CHANGELOG.md](CHANGELOG.md).

English version: [README.md](README.md)

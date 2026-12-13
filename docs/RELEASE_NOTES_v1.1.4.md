## BadSector Partitioner 1.1.4 — релиз аудита надёжности

Аудит надёжности: 11 найденных и исправленных дефектов записи и проверок,
20 новых тестов (всего 59, все зелёные). Поведение скана и планировщика не
менялось — менялась стойкость записи таблицы разделов к сбоям.

### Исправлено
- **Безопасный порядок записи GPT.** Таблица пишется от резервной копии:
  записи резервной GPT → резервный заголовок → записи основной GPT →
  основной заголовок → защитный MBR последним. Прерванная запись больше не
  оставляет «полутаблицу, похожую на целую» — запись можно просто повторить.
- **Проверка записи перечитыванием.** После каждой записи GPT/MBR таблица
  читается с диска и сверяется: подписи, CRC32 обоих заголовков, CRC таблицы
  записей и первая запись против плана. Успех отмечается только после
  подтверждения диском.
- **Предпроверка размера диска.** План для большего диска отклоняется до
  первого записанного байта; в CLI диск меньше плана — жёсткая ошибка (было
  предупреждение с продолжением).
- **MBR в CLI.** `apply` пишет тот тип таблицы, что записан в плане (раньше
  MBR-планы всегда писались как GPT).
- **Проверка чекпоинта `--resume`** (CLI и GUI): принимается только чекпоинт
  того же диска, того же размера сектора и объёма, с `next_lba` в пределах
  диска; чужой или битый отклоняется с понятным сообщением.
- **Защита от нулевого/некорректного размера сектора:** деление на ноль в
  сканере и планировщике больше невозможно; секторы меньше 512 байт
  отклоняются до записи.
- **Диски 4Kn (сектор 4096 байт).** Раскладка GPT (first/last usable LBA и
  размер области записей) считается от размера сектора: 512n — классические
  34/33 резервных, 4Kn — 6 / всего−6; планировщик и писатель пользуют общие
  функции, план и таблица всегда согласованы.
- **Крошечные диски:** MBR на диске меньше 34 секторов больше не ловит
  целочисленный андерфлоу — понятная ошибка.
- **Проверка входа `--simulate-bad`:** перевёрнутые диапазоны («500-100»)
  отклоняются, а не молча игнорируются.
- **Прозрачность выравнивания:** здоровые промежутки, исчезнувшие после
  выравнивания, пишутся в список skipped плана с причиной (раньше пропадали
  молча).
- **Стойкость к системным часам:** убраны последние `unwrap()` на
  `SystemTime` — часы, выставленные до эпохи, больше не обрушивают скан.

### Добавлено
- 20 новых тестов: `MockDisk` в памяти (любой объём, вплоть до 4 ТБ),
  round-trip GPT на 4Kn, обнаружение подменённой резервной GPT, отклонение
  плана больше диска, полностью битый диск, бэды в голове/хвосте GPT,
  прижим запаса к краям диска, крошечные диски, нулевой размер сектора,
  равенство карты при прерванном и продолженном скане. Итого 59 тестов, все
  зелёные; `cargo clippy --all-targets -- -D warnings` чистый.

### Файлы
- `BadSectorPartitioner-1.1.4.exe` — Windows 10/11 x64, портативный,
  запускать от имени администратора. Собран GitHub Actions из тега v1.1.4
  (коммит 216abb2).
- sha256: `e8141b86b051adc404b1f26fbf00489cbed0b76981b7071339167a89b461e3a3`

### Документация
- [Руководство пользователя (RU)](docs/MANUAL.ru.md)
- [User manual (EN)](docs/MANUAL.md)

### Лицензия
MIT. Внутри: неизменённый smartctl 7.4 (smartmontools, GPL-2.0+) и шрифты
Inter (OFL 1.1).

## BadSector Partitioner 1.1.4 — reliability audit release

Reliability audit: 11 defects found and fixed, 20 new tests (59 total, all
green). Scanning and planning behaviour is unchanged — what changed is how
crash-proof the partition-table write is.

### Fixed
- **Crash-safe GPT write order.** The table is written backup-first: backup
  GPT entries → backup header → primary entries → primary header →
  protective MBR last. An interrupted write can no longer leave a
  valid-looking half-written table — the write can simply be re-run.
- **Write verification by re-read.** After every GPT/MBR write the table is
  read back and checked: signatures, CRC32 of both headers, partition-entry
  CRC and the first entry against the plan. Success is reported only when
  the disk confirms it.
- **Pre-flight size checks.** A plan made for a larger drive is rejected
  before a single byte is written; in the CLI a drive smaller than the plan
  is a hard error (was a warning that continued).
- **MBR support in the CLI.** `apply` writes the table type recorded in the
  plan — MBR plans were previously always written as GPT.
- **`--resume` checkpoint validation** (CLI and GUI): a checkpoint is
  accepted only for the same drive, sector size and size, with `next_lba`
  within the drive; mismatched or corrupt checkpoints are rejected with a
  clear message.
- **Zero / invalid sector-size guards:** divide-by-zero panics in the
  scanner and planner are gone; sector sizes below 512 bytes are rejected
  before any write.
- **4Kn drives (4096-byte sectors).** The GPT layout (first/last usable LBA,
  entries-area size) is computed from the sector size: 512n keeps the
  classic 34/33 reserve sectors, 4Kn gets 6 / total−6; planner and writer
  share the same functions, so plan and table always agree.
- **Tiny-disk safety:** MBR on a drive smaller than 34 sectors no longer
  hits an integer underflow — clean error messages instead.
- **`--simulate-bad` input validation:** inverted ranges ("500-100") are
  rejected instead of being silently ignored.
- **Alignment transparency:** healthy gaps that disappear after alignment
  are recorded in the plan's skipped list with a reason (previously dropped
  silently).
- **System-clock hardening:** the last `unwrap()` calls on `SystemTime` are
  gone — a clock set before the epoch can no longer panic mid-scan.

### Added
- 20 new tests: in-memory `MockDisk` (any size, incl. 4 TB), 4Kn GPT
  round-trip, tampered-backup-GPT detection, plan-beyond-disk rejection,
  100%-bad drives, bad sectors in the GPT head/tail zones, margin clamping
  at drive edges, tiny disks, zero sector size, interrupted-scan-resume
  equality. 59 tests total, all green; `cargo clippy --all-targets --
  -D warnings` is clean.

### Files
- `BadSectorPartitioner-1.1.4.exe` — Windows 10/11 x64, portable, run as
  administrator. Built by GitHub Actions from tag v1.1.4 (commit 216abb2).
- sha256: `e8141b86b051adc404b1f26fbf00489cbed0b76981b7071339167a89b461e3a3`

### Documentation
- [User manual (EN)](docs/MANUAL.md)
- [Руководство пользователя (RU)](docs/MANUAL.ru.md)

### License
MIT. Bundled: unmodified smartctl 7.4 (smartmontools, GPL-2.0+) and Inter
fonts (OFL 1.1).

**Full Changelog**: https://github.com/DIMMSrus/BadSectorPartitioner/compare/v1.1.3...v1.1.4

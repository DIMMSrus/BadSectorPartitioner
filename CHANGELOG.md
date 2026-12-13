# Changelog

All notable changes to BadSector Partitioner are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [1.1.4] - 2026-12-12

Reliability audit release: 11 defects found and fixed, 20 new tests.

### Fixed
- **Crash-safe GPT write order.** The table is written backup-first now:
  Backup GPT entries → Backup GPT header → Primary GPT entries → Primary GPT
  header → Protective MBR last. An interrupted write can no longer leave a
  valid-looking half-written table on the drive — it can simply be re-run.
- **Write verification by re-read.** After every GPT/MBR write the table is
  read back from the disk and checked: signatures, CRC32 of both GPT headers,
  partition-entry CRC and the first partition entry against the plan (MBR:
  0x55AA signature and first entry LBA). A write is only reported successful
  when the disk confirms it.
- **Pre-flight size checks.** A plan made for a larger drive is rejected
  before a single byte is written (previously the write failed midway and
  left the drive untouched-but-half-marked); in the CLI a drive smaller than
  the plan is now a hard error (was a warning that continued).
- **MBR support in the CLI.** `apply` now writes the table type recorded in
  the plan — MBR plans were previously always written as GPT.
- **`--resume` checkpoint validation** (CLI and GUI). A checkpoint is accepted
  only for the same drive, same sector size, same drive size and with
  `next_lba` within the drive; mismatched or corrupt checkpoints are rejected
  with a clear message instead of silently producing a wrong bad-sector map.
- **Zero / invalid sector size guards.** A sector size of 0 (bad CLI flag or
  a corrupt `scan.json`) caused divide-by-zero panics in the scanner and the
  planner — now clean error messages; sector sizes below 512 bytes are
  rejected before any write.
- **4Kn drives (4096-byte sectors).** The GPT layout (first/last usable LBA
  and the entries-area size) is computed from the sector size now: 512-byte
  drives keep the classic 34/33 reserve sectors, 4Kn drives get 6/total−6.
  Planner and writer share the same functions, so plan and table always agree.
- **Tiny-disk safety.** MBR on a drive smaller than 34 sectors no longer
  hits an integer underflow; tiny drives get clean error messages.
- **`--simulate-bad` input validation.** Inverted ranges ("500-100") are
  rejected with a clear error instead of being silently ignored.
- **Alignment transparency.** Healthy gaps that disappear after alignment are
  recorded in the plan's skipped list with a reason (previously dropped
  silently).
- **System-clock hardening.** Removed the last `unwrap()` calls on
  `SystemTime` in the scanner — a clock set before the epoch can no longer
  panic in the middle of a scan.

### Added
- 20 new tests: in-memory `MockDisk` (any size, incl. 4 TB), 4Kn GPT
  round-trip, tampered-backup-GPT detection, plan-beyond-disk rejection,
  100%-bad drives, bad sectors in the GPT head/tail zones, margin clamping
  at drive edges, tiny disks, zero sector size, interrupted-scan-resume
  equality — **59 tests total, all green**; `cargo clippy --all-targets --
  -D warnings` is clean.

## [1.1.3] - 2026-12-09
### Added
- Segmented RU/EN language switch in the sidebar header (pill style); the
  choice is saved to `settings.json`.
- Bilingual README (English + Russian) with screenshots, user manual
  (docs/MANUAL.md, docs/MANUAL.ru.md).

## [1.1.2] - 2026-12-09
### Changed
- Full English parity of the GUI: scan statuses, drive kinds, partition type
  tags and schemes, planner warnings and skip reasons are translated on the fly.

## [1.1.1] - 2026-12-09
### Added
- "Passport / S.M.A.R.T." drive window with the per-attribute table and
  RU/EN attribute names by ID.

## [1.1.0] - 2026-12-09
### Added
- On-the-fly Russian/English interface, persisted in `settings.json`,
  defaults to the OS UI language.

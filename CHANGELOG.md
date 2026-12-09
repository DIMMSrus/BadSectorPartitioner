# Changelog

Notable changes of the published line. The project keeps a detailed internal development
journal; it is not published, and this file is its honest summary: only what is
confirmed by release notes and tests, no reconstruction from memory.

## 1.1.3 — 2026-12-09
- GUI: segmented RU|EN switch in the sidebar header (`widgets::lang_switch`) replaces
  the two ghost buttons; the choice is saved to settings on selection.
- `theme.rs`: stroke-width literal fixed for rustc 1.100 strictness.
- Version metadata aligned everywhere: Cargo.toml, build.rs (FILEVERSION/PRODUCTVERSION
  1,1,3,0, OriginalFilename), window title tag.
- Docs: user manual added in both languages (docs/MANUAL.md, docs/MANUAL.ru.md) plus
  per-step screenshots (EN and RU); repository READMEs rebuilt around the manual.
- Tests: 39/39. Golden build BadSectorPartitioner-1.1.3.exe (14 657 284 bytes,
  SHA-256 5f04123c42edd66cff257e0e9405011ac059d6aee3c748c4983de1610ff092be).
- License: MIT, confirmed by the project owner (an earlier kit draft carried
  GPL-3.0 — not adopted).

## 1.1.2 — 2026-12-09
- GUI is fully bilingual: Russian/English switch on the fly at all four steps
  (disk cards, scan map and zone list, partition plan, apply step); 61 new i18n keys;
  live language change without restart.
- Drive classification (system / removable / image / card reader) with localized labels;
  localized partition tags (Boot, Page file, Crash dump, Active…), tooltips, toasts,
  scan-status and KPI duration strings.
- Tests: 39/39, including i18n key parity and EN warning parity.
- Release exe: embedded icon and version resources (1.1.2), OriginalFilename updated.
  SHA-256 of the golden binary is noted in the release notes.

## 1.1.0 и 1.1.1 — 2026-12-08
- Промежуточные сборки между 1.0.1 и 1.1.2; бинарники сохранены в архиве проекта
  с пометками «работал до …». Подробности изменений — во внутреннем журнале разработки
  (не публикуется намеренно).

## 1.0.1 — 2026-12-01…08
- По жалобе пользовательницы: при внезапной потере диска скан останавливается
  с понятной ошибкой, а не зависает.
- Распознавание виртуальных дисков (`is_virtual_disk`): образы и VM-диски помечаются
  и обрабатываются без ложных предупреждений.
- Тесты: 33/33 на момент выпуска.

## 1.0.0 — 2026-11-22
- Первая публикационно-способная сборка: чанковый сканер (resume-карта в духе ddrescue,
  тайминговая классификация Good/Slow/Bad в духе Victoria), планировщик с запасом
  16 МиБ и выравниванием 1 МиБ, GPT-writer на чистом Rust с резервной копией заголовка,
  генераторы скриптов diskpart/parted, GUI на egui (русский), иконка в exe.

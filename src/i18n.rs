//! Локализация R46–R50 (версия 1.1.3): русский + английский, переключение на лету.
//!
//! Строго типизированный словарь без внешних крейтов: компилятор гарантирует,
//! что у каждого ключа есть оба перевода. Строки с параметрами — функции,
//! возвращающие String; остальное — &'static str.
//!
//! Выбор языка хранится в `badsector_data\settings.json`; если файла нет —
//! определяется системной локалью (0x0419 → RU, иначе EN).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Ru,
    En,
}

impl Default for Lang {
    fn default() -> Self {
        Self::Ru
    }
}

impl Lang {
    pub fn label(self) -> &'static str {
        match self {
            Lang::Ru => "RU",
            Lang::En => "EN",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Lang::Ru => Lang::En,
            Lang::En => Lang::Ru,
        }
    }
}

/// Настройки приложения (badsector_data\settings.json).
#[derive(Serialize, Deserialize, Default)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<Lang>,
}

impl Settings {
    pub fn path(data_dir: &std::path::Path) -> std::path::PathBuf {
        data_dir.join("settings.json")
    }

    pub fn load(data_dir: &std::path::Path) -> Self {
        std::fs::read_to_string(Self::path(data_dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &std::path::Path) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(data_dir), t);
        }
    }
}

/// Язык по умолчанию: выбор из settings.json, иначе — системная локаль
/// (0x0419 = русский → RU, остальное → EN).
pub fn load_lang(data_dir: &std::path::Path) -> Lang {
    Settings::load(data_dir).lang.unwrap_or_else(detect_lang)
}

/// Системный язык интерфейса.
pub fn detect_lang() -> Lang {
    #[cfg(windows)]
    {
        // GetUserDefaultUILanguage: младшие 9 бит — primary language;
        // 0x19 = русский.
        let lcid = unsafe {
            windows_sys::Win32::Globalization::GetUserDefaultUILanguage() as u32
        };
        if (lcid & 0x3FF) == 0x19 {
            Lang::Ru
        } else {
            Lang::En
        }
    }
    #[cfg(not(windows))]
    {
        std::env::var("LANG")
            .map(|l| l.to_lowercase().starts_with("ru"))
            .unwrap_or(false)
            .then_some(Lang::Ru)
            .unwrap_or(Lang::En)
    }
}

/// Словарь строк. Имена функций — ключи; компилятор проверяет полноту.
pub struct S;

impl S {
    // ---------- окно и навигация ----------
    pub fn window_title(l: Lang, version: &str) -> String {
        match l {
            Lang::Ru => format!("BadSector Partitioner — защита диска от битых секторов · версия {version}"),
            Lang::En => format!("BadSector Partitioner — protect a disk from bad sectors · v{version}"),
        }
    }

    pub fn nav_title(l: Lang, step: usize) -> &'static str {
        match (l, step) {
            (Lang::Ru, 0) => "Диски",
            (Lang::En, 0) => "Drives",
            (Lang::Ru, 1) => "Сканирование",
            (Lang::En, 1) => "Scan",
            (Lang::Ru, 2) => "План разметки",
            (Lang::En, 2) => "Partition Plan",
            (Lang::Ru, _) => "Применение",
            (Lang::En, _) => "Apply",
        }
    }

    pub fn nav_sub(l: Lang, step: usize) -> &'static str {
        match (l, step) {
            (Lang::Ru, 0) => "Выбор носителя",
            (Lang::En, 0) => "Select a drive",
            (Lang::Ru, 1) => "Поиск битых секторов",
            (Lang::En, 1) => "Find bad sectors",
            (Lang::Ru, 2) => "Разделы в обход бед",
            (Lang::En, 2) => "Partitions around defects",
            (Lang::Ru, _) => "Запись таблицы GPT",
            (Lang::En, _) => "Write partition table",
        }
    }

    pub fn step_badge(l: Lang, n: u32) -> String {
        match l {
            Lang::Ru => format!("Шаг {n} из 4"),
            Lang::En => format!("Step {n} of 4"),
        }
    }

    // ---------- шаг 1: диски ----------
    pub fn pick_drive_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Выбери диск",
            Lang::En => "Pick a drive",
        }
    }

    pub fn drives_sub(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Сканирование читает носитель посекторно напрямую; для физических дисков нужны права администратора.",
            Lang::En => "The scan reads the drive directly, sector by sector; physical drives require administrator rights.",
        }
    }

    pub fn btn_refresh(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "↻ Обновить список",
            Lang::En => "↻ Refresh list",
        }
    }

    pub fn busy_refreshing(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Обновление…",
            Lang::En => "Refreshing…",
        }
    }

    pub fn busy_reading(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Чтение данных…",
            Lang::En => "Reading data…",
        }
    }

    pub fn btn_smart(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Паспорт / S.M.A.R.T.",
            Lang::En => "Passport / S.M.A.R.T.",
        }
    }

    pub fn drives_found(l: Lang, n: usize) -> String {
        match l {
            Lang::Ru => format!("Найдено носителей: {n}"),
            Lang::En => format!("Drives found: {n}"),
        }
    }

    pub fn run_as_admin(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Запустить как админ",
            Lang::En => "Run as admin",
        }
    }

    pub fn admin_ok(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Права администратора",
            Lang::En => "Administrator rights",
        }
    }

    pub fn admin_no(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Без прав администратора",
            Lang::En => "No administrator rights",
        }
    }

    pub fn admin_banner_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Нет прав администратора",
            Lang::En => "No administrator rights",
        }
    }

    pub fn admin_banner_body(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Физические диски скрыты ОС. Нажми «Запустить как админ» внизу слева и подтверди запрос Windows (UAC).",
            Lang::En => "Physical drives are hidden by the OS. Click “Run as admin” at the bottom left and confirm the Windows prompt (UAC).",
        }
    }

    // ---------- шаг 2: скан ----------
    pub fn scan_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Сканирование поверхности",
            Lang::En => "Surface scan",
        }
    }

    pub fn scan_sub(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Быстрый проход чанками, посекторный разбор проблемных мест (алгоритм ddrescue + классификация Victoria).",
            Lang::En => "A fast chunked pass with sector-by-sector triage of problem areas (ddrescue algorithm + Victoria classification).",
        }
    }

    pub fn scan_modes_card(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Режим обработки проблемных секторов",
            Lang::En => "How to handle problem sectors",
        }
    }

    pub fn mode_ignore(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Игнорировать",
            Lang::En => "Ignore",
        }
    }

    pub fn mode_ignore_d(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Только чтение и карта дефектов. На диск ничего не пишется.",
            Lang::En => "Read-only and a defect map. Nothing is written to the drive.",
        }
    }

    pub fn mode_refresh(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Обновить",
            Lang::En => "Refresh",
        }
    }

    pub fn mode_refresh_d(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Перечитать и перезаписать данные обратно (лечит «медленные» сектора).",
            Lang::En => "Read back and rewrite the data in place (repairs “slow” sectors).",
        }
    }

    pub fn mode_erase(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Стирание",
            Lang::En => "Erase",
        }
    }

    pub fn mode_erase_d(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Записать нули в нечитаемые сектора. Данные в них будут стёрты!",
            Lang::En => "Write zeros into unreadable sectors. The data in them will be erased!",
        }
    }

    pub fn chunk_label(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Размер чанка быстрого прохода:",
            Lang::En => "Fast-pass chunk size:",
        }
    }

    pub fn mb(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Мб",
            Lang::En => "MB",
        }
    }

    pub fn resume_label(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Продолжить прошлый скан с чекпоинта диска",
            Lang::En => "Resume the previous scan from the drive checkpoint",
        }
    }

    pub fn resume_none(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "(сохранённого чекпоинта пока нет)",
            Lang::En => "(no checkpoint saved yet)",
        }
    }

    pub fn back_to_drives(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "← К выбору диска",
            Lang::En => "← Back to drives",
        }
    }

    pub fn start_scan(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "▶ Начать сканирование",
            Lang::En => "▶ Start scan",
        }
    }

    pub fn scan_note(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Большие диски проверяются долго — прогресс автоматически пишется в чекпоинт.",
            Lang::En => "Large drives take a long time — progress is saved to a checkpoint automatically.",
        }
    }

    // ---------- шаг 3: план ----------
    pub fn plan_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "План разметки",
            Lang::En => "Partition plan",
        }
    }

    pub fn plan_sub(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Разделы размещаются только в здоровых областях. Битые участки и защитный отступ остаются неразмеченными.",
            Lang::En => "Partitions are placed only in healthy areas. Bad regions and their safety margins stay unpartitioned.",
        }
    }

    pub fn margin_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Запас вокруг битых зон",
            Lang::En => "Margin around bad zones",
        }
    }

    pub fn margin_d(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Отступ безопасности слева и справа от каждого дефекта",
            Lang::En => "A safety margin to the left and right of each defect",
        }
    }

    pub fn minsize_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Мин. размер раздела",
            Lang::En => "Min. partition size",
        }
    }

    pub fn minsize_d(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Участки меньше порога пропускаются, чтобы не плодить мелкие тома",
            Lang::En => "Regions below the threshold are skipped to avoid tiny volumes",
        }
    }

    pub fn write_fmt_card(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Запись и форматирование",
            Lang::En => "Write & format",
        }
    }

    pub fn radio_gpt(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "GPT — современная, без лимитов",
            Lang::En => "GPT — modern, no limits",
        }
    }

    pub fn radio_mbr(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "MBR — совместимость (до 4 разделов)",
            Lang::En => "MBR — compatibility (up to 4 partitions)",
        }
    }

    pub fn mbr_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "По умолчанию выбрана текущая разметка диска. MBR: максимум 4 основных раздела, диски до 2 ТБ — для старых систем и загрузочных флешек.",
            Lang::En => "Defaults to the drive’s current partition style. MBR: up to 4 primary partitions, drives up to 2 TB — for legacy systems and bootable flash drives.",
        }
    }

    pub fn gpt_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "По умолчанию выбрана текущая разметка диска. GPT: рекомендуется для любых дисков — до 128 разделов и диски больше 2 ТБ.",
            Lang::En => "Defaults to the drive’s current partition style. GPT: recommended for any drive — up to 128 partitions and drives over 2 TB.",
        }
    }

    pub fn fmt_checkbox(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "После записи отформатировать созданные разделы (быстрый NTFS, метки из плана)",
            Lang::En => "After writing, format the created partitions (quick NTFS, labels from the plan)",
        }
    }

    pub fn fmt_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Кнопка на шаге 4 сама запишет таблицу и отформатирует разделы данных: имена задаются в списке разделов ниже (пусто — без имени), буквы назначатся автоматически, служебные (EFI/MSR/Recovery/OEM) не трогаются. Нужны права администратора.",
            Lang::En => "The step 4 button will write the table and format the data partitions: names are set in the partition list below (empty — no name), drive letters are assigned automatically, service partitions (EFI/MSR/Recovery/OEM) are untouched. Requires administrator rights.",
        }
    }

    pub fn layout_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Раскладка диска",
            Lang::En => "Drive layout",
        }
    }

    pub fn layout_stats(l: Lang, usable: &str, skipped: &str) -> String {
        match l {
            Lang::Ru => format!("полезно {usable}  ·  пропущено {skipped}"),
            Lang::En => format!("usable {usable}  ·  skipped {skipped}"),
        }
    }

    pub fn healthy_parts(l: Lang, n: usize) -> String {
        match l {
            Lang::Ru => format!("Здоровые разделы ({n})"),
            Lang::En => format!("Healthy partitions ({n})"),
        }
    }

    pub fn parts_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Имя тома можно вписать в поле у раздела; пусто — раздел останется без имени.",
            Lang::En => "Type a volume name into the field next to a partition; leave it empty to keep the partition unnamed.",
        }
    }

    pub fn name_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Без имени",
            Lang::En => "No name",
        }
    }

    pub fn no_parts(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Нет здоровых участков подходящего размера.",
            Lang::En => "No healthy regions of suitable size.",
        }
    }

    pub fn legend_healthy(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "здоровые разделы",
            Lang::En => "healthy partitions",
        }
    }

    pub fn legend_bad(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "битые + запас",
            Lang::En => "bad + margin",
        }
    }

    pub fn legend_free(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "неразмечено",
            Lang::En => "unpartitioned",
        }
    }

    // ---------- шаг 4: применение ----------
    pub fn apply_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Применение разметки",
            Lang::En => "Apply partitioning",
        }
    }

    pub fn apply_sub(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Запись новой таблицы GPT на диск. Операция необратима — прежняя таблица разделов заменяется.",
            Lang::En => "Writes a new partition table to the drive. The operation is irreversible — the previous table is replaced.",
        }
    }

    pub fn warn_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Внимание: что произойдёт при записи",
            Lang::En => "Warning: what happens on write",
        }
    }

    pub fn bullet_replace(l: Lang, mbr: bool) -> String {
        match (l, mbr) {
            (Lang::Ru, true) => "Старая таблица разделов будет полностью заменена на новую таблицу MBR.".into(),
            (Lang::Ru, false) => "Старая таблица разделов будет полностью заменена на новую таблицу GPT.".into(),
            (Lang::En, true) => "The old partition table will be fully replaced with a new MBR table.".into(),
            (Lang::En, false) => "The old partition table will be fully replaced with a new GPT table.".into(),
        }
    }

    pub fn bullet_inaccessible(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Все прежние тома и данные вне новых границ станут недоступны.",
            Lang::En => "All former volumes and data outside the new boundaries will become inaccessible.",
        }
    }

    pub fn bullet_badzones(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Битые сектора с защитным отступом останутся в неразмеченных зонах — ОС не будет к ним обращаться.",
            Lang::En => "Bad sectors with their safety margin stay inside unpartitioned zones — the OS will not touch them.",
        }
    }

    pub fn bullet_fmt(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Сразу после записи разделы данных будут отформатированы (быстрый NTFS) — весь доступ к старым данным будет потерян.",
            Lang::En => "Right after writing, the data partitions will be formatted (quick NTFS) — all access to the old data will be lost.",
        }
    }

    pub fn bullet_backup(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Перед записью обязательно сохрани резервную копию важных файлов!",
            Lang::En => "Be sure to save a backup of important files before writing!",
        }
    }

    pub fn confirm_card(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Подтверждение операции",
            Lang::En => "Confirm the operation",
        }
    }

    pub fn backup_checkbox(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Я сохранил резервную копию всех важных данных с этого диска",
            Lang::En => "I have saved a backup of all important data on this drive",
        }
    }

    pub fn confirm_prompt(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Введи слово ДА для разблокировки записи:",
            Lang::En => "Type YES to unlock the write:",
        }
    }

    pub fn confirm_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "ДА",
            Lang::En => "YES",
        }
    }

    /// Проверка секретного слова (без регистра, с обрезкой пробелов).
    pub fn is_confirmed(l: Lang, input: &str) -> bool {
        let n = input.trim().to_lowercase();
        match l {
            Lang::Ru => n == "да",
            Lang::En => n == "yes",
        }
    }

    pub fn ready_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Отметь галочку резервной копии и введи «ДА».",
            Lang::En => "Tick the backup checkbox and type “YES”.",
        }
    }

    pub fn diskpart_toggle(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Показать эквивалентный скрипт diskpart (для проверки)",
            Lang::En => "Show the equivalent diskpart script (for review)",
        }
    }

    pub fn stat_parts(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Разделов",
            Lang::En => "Partitions",
        }
    }

    pub fn stat_usable(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Полезный объём",
            Lang::En => "Usable space",
        }
    }

    pub fn stat_isolated(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Изолировано",
            Lang::En => "Isolated",
        }
    }

    pub fn stat_table(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Таблица",
            Lang::En => "Table",
        }
    }

    pub fn success_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Разметка успешно записана!",
            Lang::En => "Partitioning written successfully!",
        }
    }

    pub fn error_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Ошибка применения",
            Lang::En => "Apply error",
        }
    }

    pub fn back_to_plan(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "← Назад к плану",
            Lang::En => "← Back to plan",
        }
    }

    pub fn btn_apply(l: Lang, with_fmt: bool) -> &'static str {
        match (l, with_fmt) {
            (Lang::Ru, true) => "Применить разметку и отформатировать",
            (Lang::En, true) => "Apply layout & format",
            (Lang::Ru, false) => "Применить разметку",
            (Lang::En, false) => "Apply layout",
        }
    }

    pub fn toast_applied(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Разметка применена",
            Lang::En => "Layout applied",
        }
    }

    pub fn write_ok_msg(
        l: Lang,
        kind: &str,
        parts: usize,
        usable: &str,
        notified: bool,
        with_fmt: bool,
    ) -> String {
        let notified = if notified {
            match l {
                Lang::Ru => "Windows уведомлена.",
                Lang::En => "Windows has been notified.",
            }
        } else {
            ""
        };
        let fmt = match (l, with_fmt) {
            (Lang::Ru, true) => "Разделы данных форматируются автоматически — ход и результат появятся в этой плашке.",
            (Lang::En, true) => "The data partitions are formatted automatically — progress and the result will appear in this panel.",
            (Lang::Ru, false) => "Разделы данных можно отформатировать позже (галочка на шаге 3).",
            (Lang::En, false) => "The data partitions can be formatted later (checkbox on step 3).",
        };
        match l {
            Lang::Ru => format!(
                "Таблица {kind} записана и перечитана: {parts} разделов, полезно {usable}. {notified} {fmt} Если проводник или «Управление дисками» ещё показывают старую разметку — там же Действие → Обновить диски."
            ),
            Lang::En => format!(
                "The {kind} table has been written and read back: {parts} partitions, usable {usable}. {notified} {fmt} If File Explorer or Disk Management still shows the old layout — use Action → Refresh disks there."
            ),
        }
    }

    pub fn write_err_msg(l: Lang, err: &str) -> String {
        match l {
            Lang::Ru => format!("Не удалось записать разметку: {err}"),
            Lang::En => format!("Failed to write the partition table: {err}"),
        }
    }

    pub fn fmt_progress(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Форматирование разделов…",
            Lang::En => "Formatting partitions…",
        }
    }

    pub fn fmt_result(l: Lang, out: &str) -> String {
        match l {
            Lang::Ru => format!("Форматирование: {out}"),
            Lang::En => format!("Formatting: {out}"),
        }
    }

    pub fn fmt_retry(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Форматировать повторно",
            Lang::En => "Retry formatting",
        }
    }
}


/// Дополнение словаря R46b: прогресс скана и карточка диска в шапке шага 2.
impl S {
    pub fn phys_disk(l: Lang, n: u32) -> String {
        match l {
            Lang::Ru => format!("Физический диск {n}"),
            Lang::En => format!("Physical drive {n}"),
        }
    }

    pub fn badge_system(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "СИСТЕМНЫЙ",
            Lang::En => "SYSTEM",
        }
    }

    pub fn bridge_note(l: Lang, bm: &str) -> String {
        match l {
            Lang::Ru => format!("(мост: {bm})"),
            Lang::En => format!("(bridge: {bm})"),
        }
    }

    pub fn verify_title(l: Lang, cancelling: bool) -> &'static str {
        match (l, cancelling) {
            (Lang::Ru, true) => "Отменяю перепроверку…",
            (Lang::En, true) => "Cancelling re-verification…",
            (Lang::Ru, false) => "Перепроверка битых секторов…",
            (Lang::En, false) => "Re-verifying bad sectors…",
        }
    }

    pub fn verify_desc(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Читаем заново только проблемные LBA (до 3 попыток на каждый): подтверждаем реальные дефекты или снимаем ложные сбои контроллера/USB.",
            Lang::En => "Re-reading only the problem LBAs (up to 3 tries each): confirming real defects or clearing false controller/USB failures.",
        }
    }

    /// Единица счёта: RU «шт», EN — без единицы.
    pub fn units(l: Lang) -> &'static str {
        match l {
            Lang::Ru => " шт",
            Lang::En => "",
        }
    }

    pub fn scanning(l: Lang, cancelling: bool) -> &'static str {
        match (l, cancelling) {
            (Lang::Ru, true) => "Останавливаю…",
            (Lang::En, true) => "Stopping…",
            (Lang::Ru, false) => "Идёт сканирование…",
            (Lang::En, false) => "Scanning…",
        }
    }

    pub fn st_read(l: Lang) -> &'static str { match l { Lang::Ru => "Прочитано", Lang::En => "Read" } }
    pub fn st_bad(l: Lang) -> &'static str { match l { Lang::Ru => "Битых", Lang::En => "Bad" } }
    pub fn st_slow(l: Lang) -> &'static str { match l { Lang::Ru => "Медленных", Lang::En => "Slow" } }
    pub fn st_speed(l: Lang) -> &'static str { match l { Lang::Ru => "Скорость", Lang::En => "Speed" } }
    pub fn st_left(l: Lang) -> &'static str { match l { Lang::Ru => "Осталось", Lang::En => "Remaining" } }

    pub fn cancel_current(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Отменяю на текущем секторе…",
            Lang::En => "Cancelling at the current sector…",
        }
    }

    pub fn stop_chunk(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Останавливаю на ближайшем чанке…",
            Lang::En => "Stopping at the next chunk…",
        }
    }

    pub fn btn_stop_verify(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Остановить перепроверку",
            Lang::En => "Stop re-verification",
        }
    }

    pub fn btn_stop_scan(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Остановить сканирование (прогресс сохранится)",
            Lang::En => "Stop scanning (progress will be saved)",
        }
    }
    // ---------- R47: окно «Паспорт / S.M.A.R.T.» ----------
    pub fn smart_image_file(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Файл-образ",
            Lang::En => "Image file",
        }
    }

    pub fn smart_disk_number(l: Lang, n: u32) -> String {
        match l {
            Lang::Ru => format!("Физический диск {n}"),
            Lang::En => format!("Physical disk {n}"),
        }
    }

    pub fn smart_unavailable(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Таблица S.M.A.R.T. для этого носителя недоступна",
            Lang::En => "The S.M.A.R.T. table for this media is unavailable",
        }
    }

    pub fn smart_unknown_reason(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Причина неизвестна. Убедись, что программа запущена от имени администратора.",
            Lang::En => "The cause is unknown. Make sure the program is running as administrator.",
        }
    }

    pub fn smart_health_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Техсостояние",
            Lang::En => "Health",
        }
    }

    pub fn smart_sub_ok_smart(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "S.M.A.R.T. в норме",
            Lang::En => "S.M.A.R.T. is fine",
        }
    }

    pub fn smart_sub_ok_read(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "чтение без сбоев",
            Lang::En => "reading without errors",
        }
    }

    pub fn smart_sub_write_protected(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "защита от записи",
            Lang::En => "write protected",
        }
    }

    pub fn smart_sub_needs_check(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "требует проверки",
            Lang::En => "needs checking",
        }
    }

    pub fn smart_sub_read_error(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "ошибка чтения!",
            Lang::En => "read error!",
        }
    }

    pub fn smart_sub_no_rating(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "нет оценки",
            Lang::En => "no rating",
        }
    }

    pub fn smart_temp_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Температура",
            Lang::En => "Temperature",
        }
    }

    pub fn smart_latency_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Отклик чтения",
            Lang::En => "Read latency",
        }
    }

    pub fn smart_latency_slow(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "медленный отклик",
            Lang::En => "slow response",
        }
    }

    pub fn smart_temp_unknown(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "температура неизвестна",
            Lang::En => "temperature unknown",
        }
    }

    pub fn smart_temp_overheat(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "перегрев!",
            Lang::En => "overheating!",
        }
    }

    pub fn smart_temp_elevated(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "повышенная",
            Lang::En => "elevated",
        }
    }

    pub fn smart_temp_normal(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "норма (до 50 °C)",
            Lang::En => "normal (up to 50 °C)",
        }
    }

    pub fn smart_temp_no_sensor(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "датчик не передан",
            Lang::En => "no sensor reported",
        }
    }

    pub fn smart_temp_range(l: Lang, mn: u64, mx: u64) -> String {
        match l {
            Lang::Ru => format!("мин. {mn} · макс. {mx} °C"),
            Lang::En => format!("min {mn} · max {mx} °C"),
        }
    }

    // паспорт: метки
    pub fn pp_controller(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Контроллер",
            Lang::En => "Controller",
        }
    }

    pub fn pp_firmware(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Прошивка",
            Lang::En => "Firmware",
        }
    }

    pub fn pp_serial(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Серийный номер",
            Lang::En => "Serial number",
        }
    }

    pub fn pp_interface(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Интерфейс",
            Lang::En => "Interface",
        }
    }

    pub fn pp_volume_label(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Том и метка",
            Lang::En => "Volume & label",
        }
    }

    pub fn pp_layout_fs(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Разметка и ФС",
            Lang::En => "Layout & FS",
        }
    }

    pub fn pp_write_mode(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Режим записи",
            Lang::En => "Write mode",
        }
    }

    pub fn pp_media_capacity(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Объём носителя",
            Lang::En => "Media capacity",
        }
    }

    pub fn pp_vol_free(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Свободно на томе",
            Lang::En => "Free on volume",
        }
    }

    pub fn pp_total_sectors(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Число секторов",
            Lang::En => "Total sectors",
        }
    }

    pub fn pp_media_type(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Тип носителя",
            Lang::En => "Media type",
        }
    }

    pub fn pp_smart_table(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Таблица S.M.A.R.T.",
            Lang::En => "S.M.A.R.T. table",
        }
    }

    pub fn pp_not_provided(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Не предоставлена",
            Lang::En => "Not provided",
        }
    }

    pub fn pp_transfer_mode(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Режим передачи",
            Lang::En => "Transfer mode",
        }
    }

    pub fn pp_drive_letter(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Буква тома",
            Lang::En => "Drive letter",
        }
    }

    pub fn pp_standard(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Стандарт",
            Lang::En => "Standard",
        }
    }

    pub fn pp_total_read(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Всего прочитано",
            Lang::En => "Total read",
        }
    }

    pub fn pp_total_write(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Всего записано",
            Lang::En => "Total written",
        }
    }

    pub fn pp_rotation(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Скорость вращения",
            Lang::En => "Rotation",
        }
    }

    pub fn pp_power_cycles(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Число включений",
            Lang::En => "Power cycles",
        }
    }

    pub fn pp_power_on_hours(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Время работы",
            Lang::En => "Power-on time",
        }
    }

    pub fn pp_features(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Возможности",
            Lang::En => "Features",
        }
    }

    pub fn pp_removable(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Съёмный",
            Lang::En => "Removable",
        }
    }

    // таблица атрибутов
    pub fn smart_tbl_flash(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Экспресс-диагностика USB/Flash-носителя",
            Lang::En => "USB/Flash media express diagnostics",
        }
    }

    pub fn smart_tbl_ata(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Таблица атрибутов S.M.A.R.T.",
            Lang::En => "S.M.A.R.T. attribute table",
        }
    }

    pub fn smart_hover_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "· наведи курсор на строку для пояснения",
            Lang::En => "· hover a row for details",
        }
    }

    pub fn smart_values_toggle(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Значения:",
            Lang::En => "Values:",
        }
    }

    pub fn smart_col_check(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Проверка",
            Lang::En => "Check",
        }
    }

    pub fn smart_col_attr(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Атрибут",
            Lang::En => "Attribute",
        }
    }

    pub fn smart_col_current(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Текущ.",
            Lang::En => "Cur.",
        }
    }

    pub fn smart_col_worst(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Худш.",
            Lang::En => "Worst",
        }
    }

    pub fn smart_col_threshold(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Порог",
            Lang::En => "Thresh",
        }
    }

    pub fn smart_col_raw_hex(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Raw-значения (HEX)",
            Lang::En => "Raw values (HEX)",
        }
    }

    pub fn smart_col_value(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Значение",
            Lang::En => "Value",
        }
    }

    pub fn smart_btn_refresh(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "↻ Обновить",
            Lang::En => "↻ Refresh",
        }
    }

    pub fn smart_btn_refreshing(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "⏳ Обновление…",
            Lang::En => "⏳ Refreshing…",
        }
    }

    pub fn smart_esc_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Esc — закрыть",
            Lang::En => "Esc — close",
        }
    }

    pub fn smart_btn_close(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Закрыть",
            Lang::En => "Close",
        }
    }

}

/// Дополнение словаря R48: карточки дисков, полоса разметки, типы разделов,
/// статусы скана, предупреждения планировщика.
impl S {
    // ---------- карточки дисков (шаг 1) ----------
    pub fn drives_none_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Диски не найдены",
            Lang::En => "No drives found",
        }
    }

    pub fn drives_none_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Нажми «Обновить список» или перезапусти программу от имени администратора.",
            Lang::En => "Click “Refresh list” or restart the program as administrator.",
        }
    }

    pub fn card_disk_n(l: Lang, n: u32) -> String {
        match l {
            Lang::Ru => format!("Диск {n}"),
            Lang::En => format!("Disk {n}"),
        }
    }

    pub fn card_image(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Образ",
            Lang::En => "Image",
        }
    }

    pub fn card_basic(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Базовый",
            Lang::En => "Basic",
        }
    }

    pub fn card_removable(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Съёмный",
            Lang::En => "Removable",
        }
    }

    pub fn card_layout_parts(l: Lang, st: &str, n: usize) -> String {
        match l {
            Lang::Ru => format!("{st} · разделов: {n}"),
            Lang::En => format!("{st} · {n} parts"),
        }
    }

    pub fn card_parts_n(l: Lang, n: usize) -> String {
        match l {
            Lang::Ru => format!("разделов: {n}"),
            Lang::En => format!("{n} parts"),
        }
    }

    pub fn scan_status_clean(l: Lang, date: &str) -> String {
        match l {
            Lang::Ru => format!("Скан {date} · без ошибок"),
            Lang::En => format!("Scan {date} · no errors"),
        }
    }

    pub fn scan_status_bad(l: Lang, date: &str, n: u64) -> String {
        match l {
            Lang::Ru => format!("Скан {date} · битых: {n}"),
            Lang::En => format!("Scan {date} · bad: {n}"),
        }
    }

    pub fn scan_status_incomplete(l: Lang, date: &str) -> String {
        match l {
            Lang::Ru => format!("Скан {date} · не завершён"),
            Lang::En => format!("Scan {date} · unfinished"),
        }
    }

    // ---------- тип устройства на карточке (код из classify_drive) ----------
    pub fn kind_system(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Системный",
            Lang::En => "System",
        }
    }

    pub fn kind_image(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Файл-образ",
            Lang::En => "Image file",
        }
    }

    pub fn kind_nvme(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "NVMe",
            Lang::En => "NVMe",
        }
    }

    pub fn kind_sata(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "SATA",
            Lang::En => "SATA",
        }
    }

    pub fn kind_ide(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "IDE",
            Lang::En => "IDE",
        }
    }

    pub fn kind_usb_sata(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "USB-SATA",
            Lang::En => "USB-SATA",
        }
    }

    pub fn kind_usb_ide(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "USB-IDE",
            Lang::En => "USB-IDE",
        }
    }

    pub fn kind_usb_flash(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "USB-флешка",
            Lang::En => "USB flash drive",
        }
    }

    pub fn kind_card_reader(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Картридер",
            Lang::En => "Card reader",
        }
    }

    pub fn kind_virtual(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Виртуальный",
            Lang::En => "Virtual",
        }
    }

    pub fn kind_no_access(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Нет доступа",
            Lang::En => "No access",
        }
    }

    pub fn kind_sas(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "SAS",
            Lang::En => "SAS",
        }
    }

    pub fn kind_other(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Прочее",
            Lang::En => "Other",
        }
    }

    // ---------- полоса разметки ----------
    pub fn bar_recovery(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Восст.",
            Lang::En => "Recov.",
        }
    }

    pub fn bar_hidden(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Скрыт.",
            Lang::En => "Hid.",
        }
    }

    pub fn bar_safe(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Сейф",
            Lang::En => "Safe",
        }
    }

    pub fn bar_free(l: Lang, size: &str) -> String {
        match l {
            Lang::Ru => format!("Свободно · {size}"),
            Lang::En => format!("Free · {size}"),
        }
    }

    pub fn healthy_with(l: Lang, tags: &str) -> String {
        match l {
            Lang::Ru => format!("Исправен ({tags})"),
            Lang::En => format!("Healthy ({tags})"),
        }
    }

    pub fn tt_no_label(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "без метки",
            Lang::En => "no label",
        }
    }

    pub fn tt_no_letter(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "нет буквы",
            Lang::En => "no letter",
        }
    }

    pub fn tt_fs_unknown(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "ФС не распознана",
            Lang::En => "FS not recognized",
        }
    }

    pub fn tt_part_head(l: Lang, n: &str, typ: &str, size: &str, off: &str) -> String {
        match l {
            Lang::Ru => format!("Раздел {n}: {typ}\n{size}  ·  смещение {off} байт"),
            Lang::En => format!("Partition {n}: {typ}\n{size}  ·  offset {off} bytes"),
        }
    }

    pub fn tt_volume(l: Lang, label: &str, letters: &str, fs: &str) -> String {
        match l {
            Lang::Ru => format!("\nТом: {label} ({letters}) · {fs}"),
            Lang::En => format!("\nVolume: {label} ({letters}) · {fs}"),
        }
    }

    pub fn tt_free_head(l: Lang, size: &str, off: &str) -> String {
        match l {
            Lang::Ru => format!("Свободное место (не распределено)\n{size}  ·  смещение {off} байт"),
            Lang::En => format!("Unallocated free space\n{size}  ·  offset {off} bytes"),
        }
    }

    pub fn tt_sectors(l: Lang, n: &str) -> String {
        match l {
            Lang::Ru => format!("({n} секторов)"),
            Lang::En => format!("({n} sectors)"),
        }
    }

    /// Перевод тега тома («Система», «Загрузка», «Файл подкачки», «Активен»,
    /// «Аварийный дамп памяти»); неизвестный тег возвращается как есть.
    pub fn part_tag<'a>(l: Lang, tag: &'a str) -> &'a str {
        match (l, tag) {
            (Lang::En, "Система") => "System",
            (Lang::En, "Загрузка") => "Boot",
            (Lang::En, "Файл подкачки") => "Page file",
            (Lang::En, "Активен") => "Active",
            (Lang::En, "Аварийный дамп памяти") => "Crash dump",
            _ => tag,
        }
    }

    /// Тип раздела (wininfo): EN-вариант из type_en, иначе RU-строка.
    pub fn part_type<'a>(l: Lang, ru: &'a str, en: &'a str) -> &'a str {
        match l {
            Lang::Ru => ru,
            Lang::En => {
                if en.is_empty() {
                    ru
                } else {
                    en
                }
            }
        }
    }

    /// Схема разделов/строки wininfo без таблицы (EN-замены известных строк).
    pub fn scheme_l<'a>(l: Lang, s: &'a str) -> &'a str {
        match (l, s) {
            (Lang::En, "Без таблицы (NTFS)") => "No table (NTFS)",
            (Lang::En, "Без таблицы (exFAT)") => "No table (exFAT)",
            (Lang::En, "Без таблицы (FAT)") => "No table (FAT)",
            (Lang::En, "Чистый (не размечен)") => "Blank (unallocated)",
            (Lang::En, "RAW / нестандартная") => "RAW / non-standard",
            _ => s,
        }
    }

    // ---------- шаг 2: результаты скана ----------
    pub fn map_prev(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Карта прошлого скана",
            Lang::En => "Previous scan map",
        }
    }

    pub fn map_result(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Результат сканирования",
            Lang::En => "Scan results",
        }
    }

    pub fn map_surface(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Карта поверхности диска",
            Lang::En => "Drive surface map",
        }
    }

    pub fn from_date(l: Lang, d: &str) -> String {
        match l {
            Lang::Ru => format!("от {d}"),
            Lang::En => format!("from {d}"),
        }
    }

    pub fn loaded_old_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Загружен сохранённый результат прошлой проверки этого диска — цифры ниже не из текущего запуска.",
            Lang::En => "A saved result of a previous check of this drive is loaded — the numbers below are not from the current run.",
        }
    }

    pub fn stopped_early(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Скан остановлен досрочно",
            Lang::En => "Scan stopped early",
        }
    }

    pub fn partial_plan_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "План будет построен по уже прочитанной части. Можно досканировать с места остановки.",
            Lang::En => "The plan will be built from the part already read. You can resume from where it stopped.",
        }
    }

    pub fn partial_plan_built(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "План построен по прочитанной части диска. Можно вернуться на шаг 2 и досканировать.",
            Lang::En => "The plan was built from the portion read so far. You can return to step 2 and finish the scan.",
        }
    }

    pub fn stat_bad_sectors(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Битых секторов",
            Lang::En => "Bad sectors",
        }
    }

    pub fn stat_slow_sectors(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Медленных секторов",
            Lang::En => "Slow sectors",
        }
    }

    pub fn stat_read(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Прочитано",
            Lang::En => "Read",
        }
    }

    pub fn stat_scan_time(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Время скана",
            Lang::En => "Scan time",
        }
    }

    pub fn scan_err_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Ошибка сканирования",
            Lang::En => "Scan error",
        }
    }

    pub fn bad_not_found(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Битых секторов не найдено!",
            Lang::En => "No bad sectors found!",
        }
    }

    pub fn clean_surface_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Поверхность диска чистая. Можно размечать штатно или всё равно собрать план GPT.",
            Lang::En => "The drive surface is clean. You can partition normally or still build a GPT plan.",
        }
    }

    pub fn bad_found(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Найденные битые участки",
            Lang::En => "Bad regions found",
        }
    }

    pub fn zones_n(l: Lang, n: usize) -> String {
        match l {
            Lang::Ru => format!("{n} зон"),
            Lang::En => format!("{n} zones"),
        }
    }

    pub fn sectors_by(l: Lang, n: u64, sz: u64) -> String {
        match l {
            Lang::Ru => format!("{n} секторов по {sz} Б"),
            Lang::En => format!("{n} sectors × {sz} B"),
        }
    }

    pub fn more_ranges(l: Lang, n: usize) -> String {
        match l {
            Lang::Ru => format!("… и ещё {n} участков"),
            Lang::En => format!("… and {n} more regions"),
        }
    }

    pub fn rescan_btn(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "↻ Сканировать заново",
            Lang::En => "↻ Scan again",
        }
    }

    pub fn resume_scan_btn(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "▶ Продолжить скан",
            Lang::En => "▶ Resume scan",
        }
    }

    pub fn recheck_btn(l: Lang, n: usize) -> String {
        match l {
            Lang::Ru => format!("Перепроверить битые ({n})"),
            Lang::En => format!("Re-check bad ({n})"),
        }
    }

    pub fn next_plan_btn(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Далее: план разметки →",
            Lang::En => "Next: partition plan →",
        }
    }

    pub fn sysdisk_scan_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Сканировать в режиме чтения безопасно, но применять разметку НЕЛЬЗЯ — ОС перестанет загружаться.",
            Lang::En => "Scanning in read mode is safe, but applying a layout is NOT allowed — the OS would stop booting.",
        }
    }

    // карта поверхности: подсказки сегментов
    pub fn map_status(l: Lang, code: u32) -> &'static str {
        match (l, code) {
            (Lang::Ru, 2) => "медленный",
            (Lang::Ru, 1) => "прочитан",
            (Lang::Ru, _) => "не прочитан",
            (Lang::En, 2) => "slow",
            (Lang::En, 1) => "read",
            (Lang::En, _) => "unread",
        }
    }

    pub fn legend_map_healthy(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "здоровые",
            Lang::En => "healthy",
        }
    }

    pub fn legend_map_slow(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "медленные",
            Lang::En => "slow",
        }
    }

    pub fn legend_map_bad(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "битые",
            Lang::En => "bad",
        }
    }

    pub fn legend_map_unread(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "не прочитано",
            Lang::En => "unread",
        }
    }

    // тосты перепроверки
    pub fn recheck_cancelled(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Перепроверка отменена — список битых не изменён",
            Lang::En => "Re-check cancelled — bad list unchanged",
        }
    }

    pub fn recheck_confirmed(l: Lang, n: usize) -> String {
        match l {
            Lang::Ru => format!("Перепроверка: подтверждено {n} битых секторов"),
            Lang::En => format!("Re-check: {n} bad sectors confirmed"),
        }
    }

    pub fn recheck_cleared(l: Lang, cleared: usize, confirmed: usize) -> String {
        match l {
            Lang::Ru => format!("Перепроверка: снято {cleared} ложных (глюк адаптера), подтверждено {confirmed}"),
            Lang::En => format!("Re-check: {cleared} false ones cleared (adapter glitch), {confirmed} confirmed"),
        }
    }

    pub fn recheck_failed(l: Lang, e: &str) -> String {
        match l {
            Lang::Ru => format!("Перепроверка прервана: {e}"),
            Lang::En => format!("Re-check interrupted: {e}"),
        }
    }

    pub fn scan_failed(l: Lang, e: &str) -> String {
        match l {
            Lang::Ru => format!("Скан прерван: {e}"),
            Lang::En => format!("Scan interrupted: {e}"),
        }
    }

    // ---------- шаг 3 ----------
    pub fn sched_warn_title(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Предупреждения планировщика",
            Lang::En => "Planner warnings",
        }
    }

    pub fn minsize_hint(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Подсказка: уменьши «Мин. размер раздела» выше — здоровые куски есть, но они меньше текущего порога.",
            Lang::En => "Tip: reduce “Min partition size” above — there are healthy chunks, but they are smaller than the current threshold.",
        }
    }

    pub fn isolated_zones(l: Lang, n: usize) -> String {
        match l {
            Lang::Ru => format!("Изолированные зоны ({n})"),
            Lang::En => format!("Isolated zones ({n})"),
        }
    }

    pub fn back_to_scan_btn(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "← Назад к скану",
            Lang::En => "← Back to scan",
        }
    }

    pub fn script_diskpart_btn(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "↓ Скрипт diskpart",
            Lang::En => "↓ diskpart script",
        }
    }

    pub fn script_parted_btn(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "↓ Скрипт parted",
            Lang::En => "↓ parted script",
        }
    }

    pub fn saved_to(l: Lang, p: &str) -> String {
        match l {
            Lang::Ru => format!("Сохранено: {p}"),
            Lang::En => format!("Saved: {p}"),
        }
    }

    pub fn save_err(l: Lang, e: &str) -> String {
        match l {
            Lang::Ru => format!("Ошибка сохранения: {e}"),
            Lang::En => format!("Save error: {e}"),
        }
    }

    pub fn next_apply_btn(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Далее: применение →",
            Lang::En => "Next: apply →",
        }
    }

    // ---------- шаг 4: ошибки применения ----------
    pub fn apply_failed(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Применение не удалось",
            Lang::En => "Apply failed",
        }
    }

    pub fn launch_failed(l: Lang, e: &str) -> String {
        match l {
            Lang::Ru => format!("Не удалось: {e}"),
            Lang::En => format!("Failed: {e}"),
        }
    }

    pub fn err_size_mismatch(l: Lang, a: u64, b: u64) -> String {
        match l {
            Lang::Ru => format!("Размер диска ({a} байт) не совпадает с планом ({b} байт). Отмена."),
            Lang::En => format!("Drive size ({a} bytes) does not match the plan ({b} bytes). Aborting."),
        }
    }

    pub fn err_gpt_not_confirmed(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "GPT не подтвердился при перечитывании — запись не применилась!",
            Lang::En => "GPT did not verify on re-read — the write did not apply!",
        }
    }

    pub fn err_55aa(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Защитная подпись 55AA не подтвердилась при перечитывании!",
            Lang::En => "The 55AA protective signature did not verify on re-read!",
        }
    }

    pub fn err_gpt_leftover(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "На диске остался заголовок GPT — MBR не применился!",
            Lang::En => "A GPT header remains on the drive — the MBR did not apply!",
        }
    }

    pub fn err_mbr_empty(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Таблица разделов MBR пуста при перечитывании!",
            Lang::En => "The MBR partition table is empty on re-read!",
        }
    }

    pub fn err_reread(l: Lang) -> &'static str {
        match l {
            Lang::Ru => "Не удалось перечитать записанную таблицу (проверь диск).",
            Lang::En => "Could not re-read the written table (check the drive).",
        }
    }

    // форматирование: перевод известных RU-фрагментов вывода powershell
    pub fn fmt_out_l(l: Lang, out: &str) -> String {
        match l {
            Lang::Ru => out.to_string(),
            Lang::En => out
                .replace("ОШИБКА", "ERROR")
                .replace("нет буквы", "no letter")
                .replace("данные-разделы не найдены", "no data partitions found"),
        }
    }

    // ---------- единицы (EN) ----------
    /// «512 Гб» → «512 GB» для английского интерфейса (десятичные единицы).
    pub fn size_l(l: Lang, s: &str) -> String {
        match l {
            Lang::Ru => s.to_string(),
            Lang::En => s
                .replace(',', ".")
                .replace(" Тб", " TB")
                .replace(" ТБ", " TB")
                .replace(" Гб", " GB")
                .replace(" ГБ", " GB")
                .replace(" Мб", " MB")
                .replace(" МБ", " MB")
                .replace(" Кб", " KB")
                .replace(" КБ", " KB"),
        }
    }

    /// «149 Мб/с» → «149 MB/s».
    pub fn speed_l(l: Lang, s: &str) -> String {
        match l {
            Lang::Ru => s.to_string(),
            Lang::En => Self::size_l(l, s).replace(" Кб/с", " KB/s").replace("/с", "/s"),
        }
    }

    /// «5 мин 12 с» → «5 min 12 s».
    pub fn dur_l(l: Lang, s: &str) -> String {
        match l {
            Lang::Ru => s.to_string(),
            Lang::En => s.replace(" мин ", " min ").replace(" с", " s"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R46: секретное слово подтверждения — ДА (ru) / YES (en).
    #[test]
    fn r46_confirm_words() {
        assert!(S::is_confirmed(Lang::Ru, "да"));
        assert!(S::is_confirmed(Lang::Ru, "  ДА "));
        assert!(!S::is_confirmed(Lang::Ru, "yes"));
        assert!(S::is_confirmed(Lang::En, "YES"));
        assert!(S::is_confirmed(Lang::En, " yes "));
        assert!(!S::is_confirmed(Lang::En, "да"));
    }

    /// R46: настройки — сериализация и чтение выбора языка.
    #[test]
    fn r46_settings_roundtrip() {
        let dir = std::env::temp_dir().join(format!("bs_i18n_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut st = Settings::default();
        st.lang = Some(Lang::En);
        st.save(&dir);
        assert!(Settings::path(&dir).exists());
        assert_eq!(Settings::load(&dir).lang, Some(Lang::En));
        st.lang = Some(Lang::Ru);
        st.save(&dir);
        assert_eq!(Settings::load(&dir).lang, Some(Lang::Ru));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// R47: ключи окна S.M.A.R.T. непустые на обоих языках.
    #[test]
    fn r47_smart_window_keys() {
        for l in [Lang::Ru, Lang::En] {
            assert!(!S::smart_unavailable(l).is_empty());
            assert!(!S::smart_health_title(l).is_empty());
            assert!(!S::smart_sub_ok_smart(l).is_empty());
            assert!(!S::smart_sub_no_rating(l).is_empty());
            assert!(!S::smart_temp_title(l).is_empty());
            assert!(!S::smart_temp_range(l, 20, 45).contains("мин") == (l == Lang::En));
            for k in [
                S::pp_controller(l),
                S::pp_firmware(l),
                S::pp_serial(l),
                S::pp_interface(l),
                S::pp_volume_label(l),
                S::pp_layout_fs(l),
                S::pp_write_mode(l),
                S::pp_media_capacity(l),
                S::pp_vol_free(l),
                S::pp_total_sectors(l),
                S::pp_media_type(l),
                S::pp_smart_table(l),
                S::pp_not_provided(l),
                S::pp_transfer_mode(l),
                S::pp_drive_letter(l),
                S::pp_standard(l),
                S::pp_total_read(l),
                S::pp_total_write(l),
                S::pp_rotation(l),
                S::pp_power_cycles(l),
                S::pp_power_on_hours(l),
                S::pp_features(l),
                S::pp_removable(l),
                S::smart_tbl_flash(l),
                S::smart_tbl_ata(l),
                S::smart_hover_hint(l),
                S::smart_values_toggle(l),
                S::smart_col_check(l),
                S::smart_col_attr(l),
                S::smart_col_current(l),
                S::smart_col_worst(l),
                S::smart_col_threshold(l),
                S::smart_col_raw_hex(l),
                S::smart_col_value(l),
                S::smart_btn_refresh(l),
                S::smart_btn_refreshing(l),
                S::smart_esc_hint(l),
                S::smart_btn_close(l),
            ] {
                assert!(!k.is_empty());
            }
        }
    }

    /// R48: ключи карточек/полосы/планировщика непустые, перевод тегов и схем.
    #[test]
    fn r48_r48_keys() {
        for l in [Lang::Ru, Lang::En] {
            for k in [
                S::drives_none_title(l),
                S::drives_none_hint(l),
                S::card_image(l),
                S::card_basic(l),
                S::card_removable(l),
                S::kind_system(l),
                S::kind_usb_flash(l),
                S::kind_card_reader(l),
                S::kind_virtual(l),
                S::kind_other(l),
                S::bar_recovery(l),
                S::bar_hidden(l),
                S::bar_safe(l),
                S::tt_no_label(l),
                S::tt_no_letter(l),
                S::tt_fs_unknown(l),
                S::map_prev(l),
                S::map_result(l),
                S::map_surface(l),
                S::loaded_old_hint(l),
                S::stopped_early(l),
                S::partial_plan_hint(l),
                S::partial_plan_built(l),
                S::stat_bad_sectors(l),
                S::stat_slow_sectors(l),
                S::stat_read(l),
                S::stat_scan_time(l),
                S::scan_err_title(l),
                S::bad_not_found(l),
                S::clean_surface_hint(l),
                S::bad_found(l),
                S::rescan_btn(l),
                S::resume_scan_btn(l),
                S::next_plan_btn(l),
                S::sysdisk_scan_hint(l),
                S::sched_warn_title(l),
                S::minsize_hint(l),
                S::back_to_scan_btn(l),
                S::script_diskpart_btn(l),
                S::script_parted_btn(l),
                S::next_apply_btn(l),
                S::apply_failed(l),
                S::err_reread(l),
                S::err_55aa(l),
                S::err_gpt_leftover(l),
                S::err_mbr_empty(l),
                S::err_gpt_not_confirmed(l),
            ] {
                assert!(!k.is_empty());
            }
            assert!(S::card_disk_n(l, 3).contains('3'));
            assert!(!S::scan_status_clean(l, "01.01.2026").is_empty());
            assert!(!S::scan_status_bad(l, "01.01.2026", 5).is_empty());
            assert!(!S::scan_status_incomplete(l, "01.01.2026").is_empty());
            assert!(S::zones_n(l, 3).contains('3'));
            assert!(S::recheck_btn(l, 7).contains('7'));
        }
        // перевод тегов: известные → EN, неизвестный — как есть
        assert_eq!(S::part_tag(Lang::En, "Файл подкачки"), "Page file");
        assert_eq!(S::part_tag(Lang::En, "Система"), "System");
        assert_eq!(S::part_tag(Lang::En, "нет такого"), "нет такого");
        assert_eq!(S::part_tag(Lang::Ru, "Система"), "Система");
        // схемы
        assert_eq!(S::scheme_l(Lang::En, "Без таблицы (NTFS)"), "No table (NTFS)");
        assert_eq!(S::scheme_l(Lang::En, "MBR"), "MBR");
        // размер/скорость/длительность
        assert_eq!(S::size_l(Lang::En, "512 Гб"), "512 GB");
        assert_eq!(S::size_l(Lang::En, "7,74 ГБ"), "7.74 GB");
        assert_eq!(S::size_l(Lang::Ru, "7,74 Гб"), "7,74 Гб");
        assert_eq!(S::speed_l(Lang::En, "149 Мб/с"), "149 MB/s");
        assert_eq!(S::dur_l(Lang::En, "5 мин 12 с"), "5 min 12 s");
        // вывод powershell-форматирования
        assert!(S::fmt_out_l(Lang::En, "[C:] ОШИБКА").contains("ERROR"));
        assert_eq!(S::fmt_out_l(Lang::Ru, "[C:] ОШИБКА"), "[C:] ОШИБКА");
    }

    /// R46: у обоих языков все ключи словаря непустые (выборочная проверка).
    #[test]
    fn r46_dictionary_complete() {
        for l in [Lang::Ru, Lang::En] {
            for n in 0..4 {
                assert!(!S::nav_title(l, n).is_empty());
                assert!(!S::nav_sub(l, n).is_empty());
            }
            assert!(!S::window_title(l, "1.1.3").is_empty());
            assert!(!S::fmt_hint(l).is_empty());
            assert!(!S::confirm_prompt(l).is_empty());
        }
    }
}

//! Обёртка над `smartctl --json -a <disk>` с полным русским декодером атрибутов
//! в духе CrystalDiskInfo (паспорт накопителя, техсостояние, температура, таблица
//! атрибутов ATA и NVMe с понятными значениями и Raw HEX).

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Уровень состояния диска или отдельного атрибута (как кружки в CrystalDiskInfo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SmartLevel {
    #[default]
    Unknown,
    /// Синий индикатор CrystalDiskInfo — «Хорошо»
    Good,
    /// Жёлтый индикатор CrystalDiskInfo — «Тревога»
    Caution,
    /// Красный индикатор CrystalDiskInfo — «Плохо»
    Bad,
}

/// Строка таблицы атрибутов S.M.A.R.T. (ATA или NVMe).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SmartAttrRow {
    /// Шестнадцатеричный код («01», «05», «C5» и т.д.)
    pub id_hex: String,
    /// Понятное русское название атрибута
    pub name_ru: String,
    /// Подсказка при наведении курсора простым языком
    pub hint_ru: String,
    /// Название атрибута на английском (R47)
    #[serde(default)]
    pub name_en: String,
    /// Английская подсказка (R47)
    #[serde(default)]
    pub hint_en: String,
    /// Значение с английскими единицами (R47)
    #[serde(default)]
    pub human_value_en: String,
    /// Нормализованное текущее значение (для ATA; у NVMe отсутствует)
    pub current: Option<u64>,
    /// Худшее нормализованное значение за историю (для ATA)
    pub worst: Option<u64>,
    /// Критический порог отказа производителя (для ATA)
    pub thresh: Option<u64>,
    /// Расшифрованное человекочитаемое значение на русском («0 сект.», «30 °C», «1 508 ч»)
    pub human_value: String,
    /// Сырое шестнадцатеричное значение как в CrystalDiskInfo («000000000000»)
    pub raw_hex: String,
    /// Оценка состояния конкретной строки
    pub level: SmartLevel,
}
impl SmartAttrRow {
    fn lang_field<'a>(
        lang: crate::i18n::Lang,
        ru: &'a str,
        en: &'a str,
    ) -> &'a str {
        match lang {
            crate::i18n::Lang::Ru => ru,
            crate::i18n::Lang::En => {
                if en.is_empty() {
                    ru
                } else {
                    en
                }
            }
        }
    }

    /// R47: название атрибута на языке интерфейса (EN с fallback на RU).
    pub fn name_l(&self, lang: crate::i18n::Lang) -> &str {
        Self::lang_field(lang, &self.name_ru, &self.name_en)
    }

    /// R47: подсказка на языке интерфейса (EN с fallback на RU).
    pub fn hint_l(&self, lang: crate::i18n::Lang) -> &str {
        Self::lang_field(lang, &self.hint_ru, &self.hint_en)
    }

    /// R47: значение с единицами на языке интерфейса (EN с fallback на RU).
    pub fn value_l(&self, lang: crate::i18n::Lang) -> &str {
        Self::lang_field(lang, &self.human_value, &self.human_value_en)
    }
}


#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SmartSummary {
    pub available: bool,
    #[serde(default)]
    pub is_nvme: bool,
    /// Носитель без аппаратной таблицы SMART (USB-флешка, картридер, образ) —
    /// проверен прямой диагностикой контроллера, защиты от записи и чтения секторов.
    #[serde(default)]
    pub is_flash_fallback: bool,
    /// Контроллер USB по VID:PID и сигнатуре прошивки («Alcor Micro [058F:6366]»)
    #[serde(default)]
    pub usb_controller_ru: Option<String>,
    /// Строка режима записи («Разрешена» / «Только чтение (Lock)!»)
    #[serde(default)]
    pub write_status_ru: Option<String>,
    /// Схема разделов и ФС («MBR · FAT32», «GPT · NTFS»)
    #[serde(default)]
    pub partition_fs_ru: Option<String>,
    /// Свободное место тома («7,4 ГБ (95 %)»)
    #[serde(default)]
    pub vol_free_ru: Option<String>,
    /// Метка тома вместе с буквой («M: · WIN11_GAME_»)
    #[serde(default)]
    pub volume_label_ru: Option<String>,
    /// Число секторов носителя («15 126 528 (по 512 Б)»)
    #[serde(default)]
    pub total_sectors_ru: Option<String>,
    /// Измеренный отклик чтения флешки/карты в миллисекундах
    #[serde(default)]
    pub read_latency_ms: Option<f64>,
    /// Модель самого накопителя (даже если он подключён через внешний USB-мост)
    #[serde(default)]
    pub model: Option<String>,
    /// Семейство дисков из базы smartctl (если известно)
    #[serde(default)]
    pub family: Option<String>,
    /// Ёмкость накопителя в байтах по паспорту SMART
    #[serde(default)]
    pub capacity_bytes: Option<u64>,
    /// Серийный номер накопителя
    #[serde(default)]
    pub serial: Option<String>,
    /// Версия прошивки
    #[serde(default)]
    pub firmware: Option<String>,
    /// Интерфейс на русском («NVM Express», «Serial ATA», «USB · Serial ATA»)
    #[serde(default)]
    pub interface_ru: Option<String>,
    /// Режим передачи («SATA/150 | SATA/300», «SATA/600 | SATA/600», «NVMe 1.4»)
    #[serde(default)]
    pub transfer_mode_ru: Option<String>,
    /// Стандарт протокола («NVM Express 1.4», «ACS-3 · SATA 3.1»)
    #[serde(default)]
    pub standard_ru: Option<String>,
    /// Поддерживаемые возможности («S.M.A.R.T., TRIM, кэш записи»)
    #[serde(default)]
    pub features_ru: Option<String>,
    /// То же на английском (R47)
    #[serde(default)]
    pub features_en: Option<String>,
    /// Скорость вращения шпинделя («5400 об/мин» или «---- (SSD)»)
    #[serde(default)]
    pub rotation_ru: Option<String>,
    /// Форм-фактор («2,5 дюйма», «3,5 дюйма» и т.д.)
    #[serde(default)]
    pub form_factor_ru: Option<String>,
    /// Общий статус («PASSED» / «FAILED» для обратной совместимости)
    pub health: Option<String>,
    /// Итоговая оценка состояния в стиле CrystalDiskInfo
    #[serde(default)]
    pub verdict_level: SmartLevel,
    /// Остаток ресурса SSD/NVMe в процентах (например, 93 %)
    #[serde(default)]
    pub health_pct: Option<u8>,
    /// Краткое понятное резюме на русском языке
    #[serde(default)]
    pub verdict_summary_ru: String,
    /// То же на английском (R47)
    #[serde(default)]
    pub verdict_summary_en: String,
    /// Скорость вращения на английском («5400 RPM»)
    #[serde(default)]
    pub rotation_en: Option<String>,
    /// Форм-фактор на английском («2.5 inch»)
    #[serde(default)]
    pub form_factor_en: Option<String>,
    /// Режим записи на английском («Allowed» / «Read-only (Lock)!»)
    #[serde(default)]
    pub write_status_en: Option<String>,
    /// Свободное место на английском («7.4 GB (95 %)»)
    #[serde(default)]
    pub vol_free_en: Option<String>,
    /// Число секторов на английском
    #[serde(default)]
    pub total_sectors_en: Option<String>,
    /// Интерфейс на английском (R47)
    #[serde(default)]
    pub interface_en: Option<String>,
    /// Стандарт на английском (R47)
    #[serde(default)]
    pub standard_en: Option<String>,
    /// USB-контроллер на английском (R47)
    #[serde(default)]
    pub usb_controller_en: Option<String>,
    /// Метка тома на английском (R47)
    #[serde(default)]
    pub volume_label_en: Option<String>,
    pub reallocated: Option<u64>,       // ID 5
    pub pending: Option<u64>,           // ID 197
    pub uncorrectable: Option<u64>,     // ID 198
    pub power_on_hours: Option<u64>,    // ID 9
    #[serde(default)]
    pub power_cycles: Option<u64>,      // ID 12 / NVMe power_cycles
    #[serde(default)]
    pub host_reads_gb: Option<u64>,     // Всего прочитано хостом, ГБ
    #[serde(default)]
    pub host_writes_gb: Option<u64>,    // Всего записано хостом, ГБ
    pub temperature_c: Option<u64>,     // ID 194 / NVMe
    #[serde(default)]
    pub temp_min_c: Option<u64>,
    #[serde(default)]
    pub temp_max_c: Option<u64>,
    /// Полная таблица атрибутов на русском языке
    #[serde(default)]
    pub attributes: Vec<SmartAttrRow>,
    pub raw_json: Option<String>,
    pub warnings: Vec<String>,
    /// R47: английские варианты предупреждений (индексы совпадают с `warnings`).
    #[serde(default)]
    pub warnings_en: Vec<String>,
    /// Диагностические сообщения smartctl (почему не удалось прочитать и т.д.)
    #[serde(default)]
    pub messages: Vec<String>,
}

impl SmartSummary {
    /// Выбор поля по языку: EN-вариант, если задан и язык английский (R47).
    pub fn pick<'a>(lang: crate::i18n::Lang, ru: &'a Option<String>, en: &'a Option<String>) -> Option<&'a str> {
        match lang {
            crate::i18n::Lang::Ru => ru.as_deref(),
            crate::i18n::Lang::En => en.as_deref().or(ru.as_deref()),
        }
    }

    /// Есть ли хоть один содержательный показатель (а не пустой ответ с ошибкой).
    pub fn has_data(&self) -> bool {
        !self.attributes.is_empty()
            || self.health.is_some()
            || self.reallocated.is_some()
            || self.pending.is_some()
            || self.uncorrectable.is_some()
            || self.power_on_hours.is_some()
            || self.temperature_c.is_some()
    }

    /// Короткое русское слово для блока «Техсостояние» (как в CrystalDiskInfo).
    pub fn verdict_word_ru(&self) -> &'static str {
        match (self.is_flash_fallback, self.verdict_level) {
            (true, SmartLevel::Good) => "Проверено",
            (_, SmartLevel::Good) => "Хорошо",
            (_, SmartLevel::Caution) => "Тревога",
            (_, SmartLevel::Bad) => "Плохо",
            (_, SmartLevel::Unknown) => "Неизвестно",
        }
    }

    /// Короткое слово статуса с учётом языка (R47).
    pub fn verdict_word(&self, lang: crate::i18n::Lang) -> &'static str {
        use crate::i18n::Lang;
        match (self.is_flash_fallback, self.verdict_level) {
            (true, SmartLevel::Good) => match lang {
                Lang::Ru => "Проверено",
                Lang::En => "Verified",
            },
            (_, SmartLevel::Good) => match lang {
                Lang::Ru => "Хорошо",
                Lang::En => "Good",
            },
            (_, SmartLevel::Caution) => match lang {
                Lang::Ru => "Тревога",
                Lang::En => "Caution",
            },
            (_, SmartLevel::Bad) => match lang {
                Lang::Ru => "Плохо",
                Lang::En => "Bad",
            },
            (_, SmartLevel::Unknown) => match lang {
                Lang::Ru => "Неизвестно",
                Lang::En => "Unknown",
            },
        }
    }
}

/// Разделение разрядов пробелами: `17703` -> `"17 703"`.
pub fn fmt_int(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// Десятичные гигабайты как в заголовке CrystalDiskInfo: `512110190592` -> `"512,1 ГБ"`.
pub fn fmt_decimal_gb(bytes: u64) -> String {
    if bytes >= 1_000_000_000_000 {
        let tb = bytes as f64 / 1_000_000_000_000.0;
        format!("{:.2} ТБ", tb).replace('.', ",")
    } else if bytes >= 1_000_000_000 {
        let gb = bytes as f64 / 1_000_000_000.0;
        format!("{:.1} ГБ", gb).replace('.', ",")
    } else {
        let mb = bytes as f64 / 1_000_000.0;
        format!("{:.0} МБ", mb)
    }
}

/// Запуск smartctl без мигания консольного окна в Windows и с защитным таймаутом
/// (зависший картридер или дешёвая флешка не должны вешать опрос SMART).
fn run_smartctl(cand: &str, disk: &str, extra: &[&str]) -> Option<String> {
    let mut args: Vec<&str> = vec!["-a", "--json"];
    args.extend_from_slice(extra);
    run_smartctl_args(cand, disk, &args)
}

/// Запуск vendor-smartctl с жёстким таймаутом: зависший мост убивается через 4 с.
fn run_smartctl_args(cand: &str, disk: &str, args: &[&str]) -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let mut cmd = std::process::Command::new(cand);
    cmd.args(args);
    cmd.arg(disk);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let mut stdout_pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });

    let deadline = Instant::now() + Duration::from_secs(4);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }?;

    let out = reader.join().ok()?;
    if status.success() || !out.is_empty() {
        let text = String::from_utf8_lossy(&out).to_string();
        if !text.trim().is_empty() {
            return Some(text);
        }
    }
    None
}

/// Номер ATA-спецификации из строки `ata_version` smartctl:
/// «ATA/ATAPI-7 T13/1532D» → 7, «ATA8-ACS» → 8, «ATA-6» → 6. Нет — None.
fn ata_major_version(s: &str) -> Option<u8> {
    if let Some(i) = s.find("ATAPI-") {
        let d: String = s[i + 6..].chars().take_while(|c| c.is_ascii_digit()).collect();
        return d.parse().ok();
    }
    if let Some(i) = s.find("ATA") {
        let rest = &s[i + 3..];
        let rest = rest.strip_prefix('-').unwrap_or(rest);
        let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        return d.parse().ok();
    }
    None
}

/// Последние `n` символов строки (ASCII-модели, безопасно для юникода).
fn tail_n(s: &str, n: usize) -> &str {
    let cut = s.len().saturating_sub(n);
    if s.is_char_boundary(cut) { &s[cut..] } else { &s[cut..] }
}

/// Подсказка SATA/PATA по суффиксам моделей эпохи ATA-6/7 (2003–2006), когда
/// в IDENTIFY нет строки SATA-транспорта: «Hitachi HTS541616J9SA00» — SATA-вариант
/// («SA»), «ST340016A» — PATA («A» без «S»). None — соглашений не знаем.
fn model_hints_sata(model: &str) -> Option<bool> {
    let m = model.trim().to_uppercase();
    // Берём последний токен: real_model может быть «Hitachi HTS541616J9SA00».
    let t = m.split_whitespace().last().unwrap_or("");
    if t.starts_with("ST3") {
        // Seagate: …AS — SATA, …A — PATA (Barracuda 7200.7/U-series)
        if t.ends_with("AS") {
            return Some(true);
        }
        if t.ends_with('A') {
            return Some(false);
        }
        return None;
    }
    if t.starts_with("HTS") || t.starts_with("HDS") {
        // Hitachi/IBM Travelstar/Deskstar: …SA\d\d — SATA, …AT\d\d — PATA
        let tail = tail_n(t, 4);
        if tail.starts_with("SA") {
            return Some(true);
        }
        if tail.starts_with("AT") {
            return Some(false);
        }
        return None;
    }
    if t.starts_with("WD") && t.len() >= 7 {
        // Western Digital: второй суффикс D — SATA (JD/KD/YD/SD/FD), B — PATA (BB/JB/LB)
        return match tail_n(t, 2) {
            "JD" | "KD" | "YD" | "SD" | "FD" => Some(true),
            "BB" | "JB" | "LB" | "EB" | "AB" | "PB" => Some(false),
            _ => None,
        };
    }
    if t.starts_with('6') && t.len() >= 7 {
        // Maxtor DiamondMax: …M0/…F0 — SATA, …L0/P0/R0/A0/J0/H0 — PATA
        return match tail_n(t, 2) {
            "M0" | "F0" => Some(true),
            "L0" | "P0" | "R0" | "A0" | "J0" | "H0" => Some(false),
            _ => None,
        };
    }
    None
}

/// Линия ATA под мостом/внутри: SATA или PATA. Строка `sata_version` в JSON —
/// признак SATA-линка (её отдаёт любой SATA-транспорт через IDENTIFY).
/// ATA/ATAPI-5 и старше — PATA без вариантов (SATA появился в 2003).
/// ATA-8+ — SATA-эра. Серая зона ATA-6/7 (стандарт покрывал оба вида):
/// подсказка по суффиксу модели; совсем без подсказок — PATA (SATA-диски
/// тех лет строку sata_version отдают всегда).
fn sata_link(sata_ver_present: bool, ata_ver: Option<&str>, model: &str) -> Option<bool> {
    if sata_ver_present {
        return Some(true);
    }
    match ata_ver.and_then(ata_major_version) {
        Some(n) if n >= 8 => Some(true),
        Some(n) if n <= 5 => Some(false),
        _ => Some(model_hints_sata(model).unwrap_or(false)),
    }
}

/// Настоящие модель и серийник диска за USB-мостом + тип линии ATA
/// (Some(true)=SATA, Some(false)=PATA/IDE, None — нет данных): дескриптор
/// Windows отдаёт строки самого моста («WD G HM321External» у диска
/// SAMSUNG HM321HI), а SAT-проходка читает ATA IDENTIFY у самого диска.
/// None — smartctl недоступен, мост без SAT или не дождался таймаута.
/// Лёгкий `--info` (не `-a`) — зонды частые.
pub fn probe_identity(disk_path: &Path) -> Option<(String, String, Option<bool>)> {
    let targets = device_targets(disk_path);
    let modes: &[&[&str]] = &[&[], &["-d", "sat,12"], &["-d", "sat"]];
    'cand: for cand in &smartctl_candidates() {
        let mut cand_spoke = false;
        for target in &targets {
            for extra in modes {
                let mut args: Vec<&str> = vec!["--info", "--json"];
                args.extend_from_slice(extra);
                let Some(text) = run_smartctl_args(cand, target, &args) else {
                    continue;
                };
                cand_spoke = true;
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    let m = v["model_name"].as_str().unwrap_or("").trim().to_string();
                    if !m.is_empty() {
                        let s = v["serial_number"].as_str().unwrap_or("").trim().to_string();
                        let link = sata_link(
                            v.get("sata_version").is_some(),
                            v["ata_version"]["string"].as_str(),
                            &m,
                        );
                        return Some((m, s, link));
                    }
                }
            }
        }
        // этот smartctl отвечает (пусть и без модели) — другие сборки не пробуем
        if cand_spoke {
            break 'cand;
        }
    }
    None
}

/// Перевод `\\.\PhysicalDrive5` -> `["/dev/pd5", "\\\\.\\PhysicalDrive5"]`.
/// Cygwin-сборка smartctl понимает `/dev/pdN`, нативная Win32 — оба варианта.
fn device_targets(disk_path: &Path) -> Vec<String> {
    let raw = disk_path.to_string_lossy().to_string();
    let lower = raw.to_ascii_lowercase();
    for prefix in [r"\\.\physicaldrive", "//./physicaldrive"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return vec![format!("/dev/pd{rest}"), raw];
            }
        }
    }
    vec![raw]
}

/// Русский словарь атрибутов ATA S.M.A.R.T. (название + понятное пояснение).
/// Английские единицы для human_value: ч→h, дн.→d, раз→times, сект.→sect.,
/// мс→ms, ГБ→GB, мин→min, °C/сектора/ед. — одинаково или не встречается (R47).
fn units_to_en(s: &str) -> String {
    s.replace(" дн.)", " d)")
        .replace(" ч (", " h (")
        .replace(" ч", " h")
        .replace(" дн.", " d")
        .replace(" раз", " times")
        .replace(" сект.", " sect.")
        .replace(" мс", " ms")
        .replace(" мин", " min")
        .replace(" ГБ", " GB")
        .replace(" об/мин", " RPM")
}

/// Английские названия и подсказки ATA-атрибутов (R47; пары к ata_attr_ru).
fn ata_attr_en(id: u64, raw_name: &str) -> (String, String) {
    let (name, hint) = match id {
        1 => ("Read error rate", "Frequency of hardware read errors by the drive heads."),
        2 => ("Throughput performance", "Overall throughput of internal tests."),
        3 => ("Spin-up time", "Average time to spin the platters up to operating speed."),
        4 => ("Start/stop count", "Number of power start/stop cycles (a wear counter)."),
        5 => ("Reallocated sectors", "Bad sectors already replaced with spares. Normally 0."),
        7 => ("Seek error rate", "Frequency of head positioning misses."),
        8 => ("Seek time performance", "Efficiency of seek operations."),
        9 => ("Power-on hours", "Total hours the drive has been powered on."),
        10 => ("Spin-up retries", "Retries needed to reach rated speed."),
        11 => ("Recalibration retries", "Recalibration attempts."),
        12 => ("Power cycle count", "Full power on/off cycles."),
        170 => ("Reserved blocks (SSD)", "Available spare blocks reserved by the SSD controller."),
        171 => ("Program failures (SSD)", "Failed flash programming attempts."),
        172 => ("Erase failures (SSD)", "Failed flash erase attempts."),
        173 => ("Wear leveling (SSD)", "Flash wear leveling uniformity indicator."),
        173 | 177 => ("SSD wear indicator", "Flash wear leveling uniformity indicator."),
        174 => ("Unexpected power loss", "Power-offs without a proper shutdown command."),
        180 => ("Reserved blocks (srv)", "Lowest number of reserved blocks still available."),
        183 => ("Runtime bad blocks", "Bad blocks detected at runtime."),
        184 => ("End-to-end error", "I/O path parity errors inside the drive."),
        187 => ("Reported uncorrectable", "Uncorrectable read/write errors reported to the OS."),
        188 => ("Command timeout", "Commands that timed out."),
        189 => ("High-fly writes", "Writes with a head flying too high."),
        190 => ("Airflow temperature", "Airflow temperature inside the enclosure."),
        191 => ("G-sense error rate", "Shocks and vibration detected while operating."),
        192 => ("Power-off retract", "Emergency head parks from power loss."),
        193 => ("Load/unload cycle", "Head load/unload cycles."),
        194 => ("Temperature", "Current drive temperature."),
        195 => ("Hardware ECC recovered", "Errors corrected by hardware ECC."),
        196 => ("Reallocation events", "Reallocation attempts (can be higher than the count)."),
        197 => ("Current pending sectors", "Unstable sectors awaiting remapping — the main warning sign."),
        198 => ("Offline uncorrectable", "Uncorrectable sectors found by offline tests."),
        199 => ("UDMA CRC error", "Interface cable/transfer CRC errors."),
        200 => ("Write error rate", "Write error rate."),
        202 | 231 | 233 => ("SSD health/lifetime", "SSD health and lifetime indicators."),
        220 => ("Disk shift", "Platter shift from shock or heat."),
        222 => ("Loaded hours", "Hours with heads loaded onto the media."),
        223 => ("Load retry", "Head load retries."),
        224 => ("Load friction", "Friction from mechanical load."),
        226 => ("Load-in time", "Total head load time."),
        240 => ("Head flying hours", "Total head flight hours."),
        241 => ("Total LBAs written", "Total logical sectors written by the host."),
        242 => ("Total LBAs read", "Total logical sectors read by the host."),
        254 => ("Free fall sensor", "Free-fall events detected."),
        _ => ("", ""),
    };
    if name.is_empty() {
        (raw_name.to_string(), "Vendor-specific attribute.".to_string())
    } else {
        (name.to_string(), hint.to_string())
    }
}

/// Английские названия/подсказки строк NVMe (R47; пары к nvme_rows).
fn nvme_row_en(id_hex: &str) -> (&'static str, &'static str) {
    match id_hex {
        "01" => ("Critical warning", "NVMe controller warning bitmask (overheat, spare exhausted, read-only mode). Normally 0."),
        "02" => ("Composite temperature", "Current NVMe drive temperature."),
        "03" => ("Available spare", "Fraction of unused spare flash blocks (100% = full reserve)."),
        "04" => ("Spare threshold", "Minimum spare percentage below which the controller warns."),
        "05" => ("Percentage used", "Flash wear estimate against the rated TBW (lower is better)."),
        "06" => ("Data units read", "Data read from the drive (512 kB per unit)."),
        "07" => ("Data units written", "Data written to the drive (512 kB per unit)."),
        "08" => ("Host reads", "Number of host read commands."),
        "09" => ("Host writes", "Number of host write commands."),
        "0A" => ("Controller busy time", "Total time the controller was busy with commands."),
        "0B" => ("Power cycles", "Full power on/off cycles."),
        "0C" => ("Power-on hours", "Total hours powered on."),
        "0D" => ("Unsafe shutdowns", "Power losses without a clean shutdown."),
        "0E" => ("Media errors", "Uncorrectable flash read errors (ECC/CRC)."),
        "0F" => ("Error log entries", "NVMe error-log entries over the drive lifetime (incl. OS-rejected commands)."),
        _ => ("", ""),
    }
}

fn ata_attr_ru(id: u64, raw_name: &str) -> (String, String) {
    let (name, hint) = match id {
        1 => (
            "Ошибки чтения с поверхности",
            "Частота аппаратных ошибок при чтении секторов магнитными головками.",
        ),
        2 => (
            "Общая производительность",
            "Оценка пропускной способности накопителя во внутренних тестах.",
        ),
        3 => (
            "Время раскрутки шпинделя",
            "Среднее время разгона блинов диска от остановки до рабочих оборотов.",
        ),
        4 => (
            "Циклы старт/стоп шпинделя",
            "Сколько раз двигатель диска запускался и останавливался (обычный счётчик ресурса).",
        ),
        5 => (
            "Переназначенные сектора",
            "Повреждённые сектора, уже заменённые контроллером на резервные. В норме — 0.",
        ),
        7 => (
            "Ошибки позиционирования головок",
            "Частота промахов блока магнитных головок при поиске нужной дорожки.",
        ),
        8 => (
            "Производительность поиска дорожек",
            "Эффективность операций позиционирования магнитных головок.",
        ),
        9 => (
            "Общее время работы",
            "Суммарное количество часов, проведённых накопителем во включённом состоянии.",
        ),
        10 => (
            "Повторные попытки раскрутки",
            "Сколько раз диску не удалось раскрутить шпиндель с первой попытки. В норме — 0.",
        ),
        11 => (
            "Повторы калибровки головок",
            "Количество повторных запросов рекалибровки механики. В норме — 0.",
        ),
        12 => (
            "Число включений диска",
            "Полные циклы подачи и снятия питания с накопителя.",
        ),
        160..=169 => (
            "Счётчик сбойных блоков флеш-памяти",
            "Служебный показатель состояния банков NAND-памяти SSD.",
        ),
        170 => (
            "Доступный резерв блоков SSD",
            "Состояние пула запасных ячеек флеш-памяти SSD.",
        ),
        171 => (
            "Ошибки программирования NAND",
            "Неудачные попытки записи страницы флеш-памяти SSD.",
        ),
        172 => (
            "Ошибки стирания блоков NAND",
            "Неудачные операции очистки блока флеш-памяти SSD.",
        ),
        173 | 177 => (
            "Выравнивание износа ячеек SSD",
            "Показатель равномерности расхода циклов перезаписи флеш-памяти.",
        ),
        174 => (
            "Внезапные отключения питания",
            "Сколько раз питание пропадало без штатной команды завершения работы.",
        ),
        180 => (
            "Неиспользованные резервные блоки",
            "Остаток свободных запасных блоков для замены изношенных ячеек.",
        ),
        183 => (
            "Понижения скорости интерфейса SATA",
            "Случаи вынужденного снижения скорости линии SATA из-за помех.",
        ),
        184 => (
            "Ошибки сквозного контроля буфера (End-to-End)",
            "Ошибки чётности данных в кэш-памяти контроллера. В норме — 0.",
        ),
        187 => (
            "Неисправимые ошибки чтения (Reported UNC)",
            "Ошибки чтения, которые не удалось восстановить кодом коррекции ECC. В норме — 0.",
        ),
        188 => (
            "Таймауты команд диска",
            "Прерванные по таймауту операции (часто из-за плохого питания или кабеля).",
        ),
        189 => (
            "Запись при высоком полёте головок",
            "Случаи отклонения высоты полёта головки во время записи.",
        ),
        190 => (
            "Температура воздушного потока",
            "Температура внутри корпуса накопителя.",
        ),
        191 => (
            "Срабатывания датчика удара (G-Sense)",
            "Зафиксированные толчки или вибрации во время работы ноутбука/внешнего диска.",
        ),
        192 => (
            "Аварийные парковки головок",
            "Парковки головок при внезапном пропадании питания.",
        ),
        193 => (
            "Циклы парковки/загрузки головок",
            "Сколько раз головки выводились в парковочную зону (обычный счётчик энергосбережения).",
        ),
        194 => (
            "Температура накопителя",
            "Текущая температура датчика диска (норма до 50 °C).",
        ),
        195 => (
            "Восстановлено аппаратным ECC",
            "Счётчик ошибок чтения, успешно исправленных на лету электроникой диска.",
        ),
        196 => (
            "Операции переназначения секторов",
            "Число попыток переноса данных из сбойных секторов в резервную область. В норме — 0.",
        ),
        197 => (
            "Нестабильные сектора (ожидают проверки)",
            "Подозрительные сектора, которые не прочитались и ждут перезаписи или замены. В норме — 0.",
        ),
        198 => (
            "Неисправимые ошибки секторов",
            "Сектора, не поддающиеся чтению при фоновой проверке поверхности. В норме — 0.",
        ),
        199 => (
            "Ошибки интерфейса (CRC кабеля/моста)",
            "Ошибки контрольной суммы при передаче по кабелю SATA или USB. Не связаны с блинами диска.",
        ),
        200 => (
            "Ошибки записи (Multi-Zone)",
            "Частота ошибок при записи данных на дорожку. В норме — 0.",
        ),
        202 | 231 | 233 => (
            "Остаток ресурса SSD",
            "Оценка оставшегося срока службы флеш-памяти в процентах.",
        ),
        220 => (
            "Смещение пакета дисков",
            "Сдвиг пластин относительно шпинделя от удара или перепада температур.",
        ),
        222 => (
            "Часы работы под нагрузкой",
            "Время активного движения блока магнитных головок (без учёта простоя).",
        ),
        223 => (
            "Повторы вывода головок на диск",
            "Повторные попытки вывода головок из парковочной рампы.",
        ),
        224 => (
            "Трение при загрузке головок",
            "Сопротивление при движении головок по парковочной рампе.",
        ),
        226 => (
            "Время вывода головок из парковки",
            "Длительность перевода головок из парковочной зоны на рабочую поверхность.",
        ),
        240 => (
            "Время полёта головок",
            "Суммарное время нахождения головок над поверхностью блинов.",
        ),
        241 => (
            "Всего записано хостом (LBA)",
            "Общий объём логических блоков, записанных за всё время службы.",
        ),
        242 => (
            "Всего прочитано хостом (LBA)",
            "Общий объём логических блоков, прочитанных за всё время службы.",
        ),
        254 => (
            "Срабатывания защиты свободного падения",
            "Экстренные парковки датчиком падения.",
        ),
        _ => {
            let clean = raw_name.replace('_', " ");
            return (
                format!("Параметр производителя ({clean})"),
                "Специфический служебный счётчик прошивки данного производителя.".into(),
            );
        }
    };
    (name.into(), hint.into())
}

/// Разбор `Min/Max` из строки `raw.string` вида `"30 (Min/Max 5/57)"`.
fn parse_temp_minmax(raw_str: &str) -> (Option<u64>, Option<u64>) {
    let lower = raw_str.to_ascii_lowercase();
    let Some(idx) = lower.find("min/max") else {
        return (None, None);
    };
    let tail = &lower[idx + 7..];
    let nums: Vec<u64> = tail
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.len() >= 2 {
        (Some(nums[0]), Some(nums[1]))
    } else {
        (None, None)
    }
}

/// Форматирование понятного значения атрибута ATA на русском языке.
fn format_ata_human(
    id: u64,
    raw_val: u64,
    raw_str: &str,
    sector_bytes: u64,
    top_temp: Option<u64>,
) -> String {
    match id {
        190 | 194 => {
            let t = top_temp.unwrap_or(raw_val & 0xff);
            let (mn, mx) = parse_temp_minmax(raw_str);
            match (mn, mx) {
                (Some(a), Some(b)) => format!("{t} °C (мин. {a} / макс. {b})"),
                _ => format!("{t} °C"),
            }
        }
        9 | 222 => {
            let h = raw_val & 0x00ff_ffff; // у некоторых контроллеров старшие биты хранят минуты
            if h >= 24 {
                format!("{} ч ({} дн.)", fmt_int(h), fmt_int(h / 24))
            } else {
                format!("{} ч", fmt_int(h))
            }
        }
        240 => {
            let h = raw_val & 0x00ff_ffff;
            format!("{} ч", fmt_int(h))
        }
        3 | 226 => format!("{} мс", fmt_int(raw_val & 0xffff)),
        4 | 12 | 192 | 193 => format!("{} раз", fmt_int(raw_val)),
        5 | 196 | 197 | 198 => format!("{} сект.", fmt_int(raw_val)),
        241 | 242 => {
            let gb = (raw_val as u128 * sector_bytes.max(512) as u128) / (1024 * 1024 * 1024);
            if gb > 0 {
                format!("{} (~{} ГБ)", fmt_int(raw_val), fmt_int(gb as u64))
            } else {
                fmt_int(raw_val)
            }
        }
        _ => fmt_int(raw_val),
    }
}

/// Преобразование строки скорости SATA `"3.0 Gb/s"` в формат CrystalDiskInfo `"SATA/300"`.
fn fmt_sata_rate(s: &str) -> String {
    if s.contains("6.0") {
        "SATA/600".into()
    } else if s.contains("3.0") {
        "SATA/300".into()
    } else if s.contains("1.5") {
        "SATA/150".into()
    } else {
        s.to_string()
    }
}

/// Разбор JSON smartctl. Возвращает (summary, есть_ли_данные_SMART).
fn parse_smart_json(text: &str) -> (SmartSummary, bool) {
    let mut s = SmartSummary {
        available: true,
        raw_json: Some(text.to_string()),
        ..Default::default()
    };
    let mut has_data = false;

    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return (s, false);
    };

    let protocol = v
        .get("device")
        .and_then(|d| d.get("protocol"))
        .and_then(|p| p.as_str())
        .unwrap_or("");
    let dev_type = v
        .get("device")
        .and_then(|d| d.get("type"))
        .and_then(|p| p.as_str())
        .unwrap_or("");

    let is_plain_scsi = protocol == "SCSI"
        && v.get("ata_smart_attributes").is_none()
        && v.get("nvme_smart_health_information_log").is_none()
        && v.get("scsi_grown_defect_list").is_none();

    // Паспортные поля
    s.model = v
        .get("model_name")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("scsi_model_name").and_then(|x| x.as_str()))
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .or_else(|| {
            let vend = v.get("scsi_vendor").and_then(|x| x.as_str()).unwrap_or("").trim();
            let prod = v.get("scsi_product").and_then(|x| x.as_str()).unwrap_or("").trim();
            let joined = format!("{vend} {prod}").trim().to_string();
            if joined.is_empty() { None } else { Some(joined) }
        });
    s.family = v
        .get("model_family")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from);
    s.serial = v
        .get("serial_number")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from);
    s.firmware = v
        .get("firmware_version")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("scsi_revision").and_then(|x| x.as_str()))
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from);
    s.capacity_bytes = v
        .get("user_capacity")
        .and_then(|c| c.get("bytes"))
        .and_then(|x| x.as_u64())
        .or_else(|| v.get("nvme_total_capacity").and_then(|x| x.as_u64()));

    let logical_sector = v
        .get("logical_block_size")
        .and_then(|x| x.as_u64())
        .unwrap_or(512);

    let ata_ver: Option<String> = if protocol == "ATA" {
        v.get("ata_version")
            .and_then(|x| x.get("string"))
            .and_then(|x| x.as_str())
            .map(|st| st.split('(').next().unwrap_or(st).trim().to_string())
    } else {
        None
    };
    let sata_ver_present = v.get("sata_version").is_some();
    // Линия: SATA или PATA (R36) — для подписи интерфейса.
    let link_is_sata = sata_link(
        sata_ver_present,
        ata_ver.as_deref(),
        v["model_name"].as_str().unwrap_or(""),
    )
    .unwrap_or(true);

    // Интерфейс, стандарт, режим передачи, форм-фактор, скорость вращения
    s.interface_ru = match (protocol, dev_type) {
        ("NVMe", _) => Some("NVM Express".into()),
        ("ATA", t) if t.starts_with("sat") || t.contains("usb") => Some(
            if link_is_sata {
                "USB (SAT · Serial ATA)".into()
            } else {
                "USB (SAT · PATA/IDE)".into()
            },
        ),
        ("ATA", _) => Some(if link_is_sata {
            "Serial ATA".into()
        } else {
            "PATA (IDE)".into()
        }),
        ("SCSI", _) => Some("USB / SCSI".into()),
        _ if !protocol.is_empty() => Some(protocol.into()),
        _ => None,
    };

    if protocol == "NVMe" {
        s.is_nvme = true;
        let nv_ver = v
            .get("nvme_version")
            .and_then(|x| x.get("string"))
            .and_then(|x| x.as_str())
            .unwrap_or("1.x");
        s.standard_ru = Some(format!("NVM Express {nv_ver}"));
        s.transfer_mode_ru = Some(format!("NVMe {nv_ver} (PCIe)"));
        s.rotation_ru = Some("---- (SSD)".into());
        s.features_ru = Some("S.M.A.R.T., TRIM, кэш записи".into());
        s.features_en = Some("S.M.A.R.T., TRIM, write cache".into());
    } else if protocol == "ATA" {
        let sata_ver = v
            .get("sata_version")
            .and_then(|x| x.get("string"))
            .and_then(|x| x.as_str())
            .map(String::from);
        s.standard_ru = match (sata_ver.as_deref(), ata_ver.as_deref()) {
            (Some(sv), Some(av)) => Some(format!("{sv} · {av}")),
            (Some(sv), None) => Some(sv.into()),
            (None, Some(av)) => Some(av.into()),
            (None, None) => None,
        };
        if let Some(spd) = v.get("interface_speed") {
            let cur = spd
                .get("current")
                .and_then(|x| x.get("string"))
                .and_then(|x| x.as_str())
                .map(fmt_sata_rate);
            let max = spd
                .get("max")
                .and_then(|x| x.get("string"))
                .and_then(|x| x.as_str())
                .map(fmt_sata_rate);
            s.transfer_mode_ru = match (cur, max) {
                (Some(c), Some(m)) => Some(format!("{c} | {m}")),
                (None, Some(m)) => Some(m),
                (Some(c), None) => Some(c),
                (None, None) => None,
            };
        }
        match v.get("rotation_rate").and_then(|x| x.as_u64()) {
            Some(0) => s.rotation_ru = Some("---- (SSD)".into()),
            Some(rpm) => {
                s.rotation_ru = Some(format!("{rpm} об/мин"));
                s.rotation_en = Some(format!("{rpm} RPM"));
            }
            None => {}
        }
        if let Some(ff) = v
            .get("form_factor")
            .and_then(|f| f.get("name"))
            .and_then(|x| x.as_str())
        {
            s.form_factor_ru = Some(
                ff.replace("2.5 inches", "2,5 дюйма")
                    .replace("3.5 inches", "3,5 дюйма")
                    .replace("1.8 inches", "1,8 дюйма"),
            );
            s.form_factor_en = Some(
                ff.replace("\u{a0}", " ")
                    .replace("2.5 inches", "2.5 inch")
                    .replace("3.5 inches", "3.5 inch")
                    .replace("1.8 inches", "1.8 inch"),
            );
        }
        let mut feats = vec!["S.M.A.R.T."];
        if v.get("trim")
            .and_then(|t| t.get("supported"))
            .and_then(|x| x.as_bool())
            == Some(true)
        {
            feats.push("TRIM");
        }
        if v.get("ata_smart_data")
            .and_then(|d| d.get("capabilities"))
            .and_then(|c| c.get("self_tests_supported"))
            .and_then(|x| x.as_bool())
            == Some(true)
        {
            feats.push("самотест");
        }
        if v.get("ata_sct_capabilities").is_some() {
            feats.push("SCT");
        }
        s.features_ru = Some(feats.join(", "));
        s.features_en = Some(
            feats
                .iter()
                .map(|f| {
                    if *f == "самотест" {
                        "self-test"
                    } else {
                        *f
                    }
                })
                .collect::<Vec<_>>()
                .join(", "),
        );
    }

    // Сообщения smartctl
    if let Some(msgs) = v
        .get("smartctl")
        .and_then(|m| m.get("messages"))
        .and_then(|m| m.as_array())
    {
        for m in msgs {
            if let Some(t) = m.get("string").and_then(|x| x.as_str()) {
                let t = t.trim().to_string();
                if !t.is_empty() {
                    s.messages.push(t);
                }
            }
        }
    }

    // Нормализованные верхнеуровневые счётчики
    s.temperature_c = v.get("temperature").and_then(|t| {
        let cur = t.get("current").and_then(|x| x.as_u64())?;
        let trip = t.get("drive_trip").and_then(|x| x.as_u64()).unwrap_or(0);
        if cur == 0 && (is_plain_scsi || trip == 0) {
            None
        } else {
            Some(cur)
        }
    });
    s.power_on_hours = v
        .get("power_on_time")
        .and_then(|t| t.get("hours"))
        .and_then(|x| x.as_u64());
    s.power_cycles = v.get("power_cycle_count").and_then(|x| x.as_u64());

    let mut any_prefail_tripped = false;

    // ── Таблица атрибутов ATA ──
    if let Some(table) = v
        .get("ata_smart_attributes")
        .and_then(|a| a.get("table"))
        .and_then(|t| t.as_array())
    {
        for row in table {
            let id = row.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
            let raw_name = row.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let val = row.get("value").and_then(|x| x.as_u64());
            let worst = row.get("worst").and_then(|x| x.as_u64());
            let thresh = row.get("thresh").and_then(|x| x.as_u64());
            let raw_obj = row.get("raw");
            let raw = raw_obj
                .and_then(|r| r.get("value"))
                .and_then(|x| x.as_u64());
            let raw_str = raw_obj
                .and_then(|r| r.get("string"))
                .and_then(|x| x.as_str())
                .unwrap_or("");

            match id {
                5 => s.reallocated = raw,
                197 => s.pending = raw,
                198 => s.uncorrectable = raw,
                9 if s.power_on_hours.is_none() => s.power_on_hours = raw.map(|x| x & 0x00ff_ffff),
                12 if s.power_cycles.is_none() => s.power_cycles = raw,
                194 => {
                    let (mn, mx) = parse_temp_minmax(raw_str);
                    s.temp_min_c = mn;
                    s.temp_max_c = mx;
                    if s.temperature_c.is_none() {
                        s.temperature_c = raw.map(|x| x & 0xff).filter(|&t| (1..=120).contains(&t));
                    }
                }
                241 => {
                    if let Some(rv) = raw {
                        let gb = (rv as u128 * logical_sector as u128) / (1024 * 1024 * 1024);
                        if gb > 0 {
                            s.host_writes_gb = Some(gb as u64);
                        }
                    }
                }
                242 => {
                    if let Some(rv) = raw {
                        let gb = (rv as u128 * logical_sector as u128) / (1024 * 1024 * 1024);
                        if gb > 0 {
                            s.host_reads_gb = Some(gb as u64);
                        }
                    }
                }
                202 | 231 | 233 if s.health_pct.is_none() => {
                    if let Some(cv) = val.filter(|&c| (1..=100).contains(&c)) {
                        s.health_pct = Some(cv as u8);
                    }
                }
                _ => {}
            }

            let raw_u = raw.unwrap_or(0);
            let tripped = match (val, thresh) {
                (Some(cv), Some(th)) if th > 0 && cv <= th => true,
                _ => false,
            };
            if tripped {
                any_prefail_tripped = true;
            }
            let row_level = if tripped {
                SmartLevel::Bad
            } else if matches!(id, 5 | 197 | 198) && raw_u > 0 {
                SmartLevel::Caution
            } else {
                SmartLevel::Good
            };

            let (name_ru, hint_ru) = ata_attr_ru(id, raw_name);
            let (name_en, hint_en) = ata_attr_en(id, raw_name);
            let human_value = format_ata_human(id, raw_u, raw_str, logical_sector, s.temperature_c);
            s.attributes.push(SmartAttrRow {
                id_hex: format!("{id:02X}"),
                name_ru,
                hint_ru,
                name_en: name_en.into(),
                hint_en: hint_en.into(),
                current: val,
                worst,
                thresh,
                human_value_en: units_to_en(&human_value),
                human_value,
                raw_hex: format!("{raw_u:012X}"),
                level: row_level,
            });

            if raw.is_some() {
                has_data = true;
            }
        }
    }

    // ── Таблица параметров NVMe (точная структура 01..0F как в CrystalDiskInfo) ──
    let mut nvme_media_errors = 0u64;
    if let Some(nvme) = v.get("nvme_smart_health_information_log") {
        s.is_nvme = true;
        let cw = nvme.get("critical_warning").and_then(|x| x.as_u64()).unwrap_or(0);
        let temp = nvme
            .get("temperature")
            .and_then(|x| x.as_u64())
            .or(s.temperature_c)
            .unwrap_or(0);
        if s.temperature_c.is_none() && temp > 0 {
            s.temperature_c = Some(temp);
        }
        let spare = nvme.get("available_spare").and_then(|x| x.as_u64()).unwrap_or(100);
        let spare_th = nvme
            .get("available_spare_threshold")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let pct_used = nvme.get("percentage_used").and_then(|x| x.as_u64()).unwrap_or(0);
        s.health_pct = Some(100u8.saturating_sub(pct_used.min(100) as u8));

        let du_read = nvme.get("data_units_read").and_then(|x| x.as_u64()).unwrap_or(0);
        let du_write = nvme.get("data_units_written").and_then(|x| x.as_u64()).unwrap_or(0);
        // Формула CrystalDiskInfo: 1 единица NVMe = 1000 * 512 байт = 512 000 байт / 1024^3
        let read_gb = ((du_read as u128 * 512_000) / (1024 * 1024 * 1024)) as u64;
        let write_gb = ((du_write as u128 * 512_000) / (1024 * 1024 * 1024)) as u64;
        s.host_reads_gb = Some(read_gb);
        s.host_writes_gb = Some(write_gb);

        let host_r = nvme.get("host_reads").and_then(|x| x.as_u64()).unwrap_or(0);
        let host_w = nvme.get("host_writes").and_then(|x| x.as_u64()).unwrap_or(0);
        let busy_m = nvme
            .get("controller_busy_time")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let pcycles = nvme
            .get("power_cycles")
            .and_then(|x| x.as_u64())
            .or(s.power_cycles)
            .unwrap_or(0);
        s.power_cycles = Some(pcycles);
        let poh = nvme
            .get("power_on_hours")
            .and_then(|x| x.as_u64())
            .or(s.power_on_hours)
            .unwrap_or(0);
        s.power_on_hours = Some(poh);
        let unsafe_sd = nvme.get("unsafe_shutdowns").and_then(|x| x.as_u64()).unwrap_or(0);
        let media_err = nvme.get("media_errors").and_then(|x| x.as_u64()).unwrap_or(0);
        nvme_media_errors = media_err;
        let err_log = nvme
            .get("num_err_log_entries")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);

        s.health = Some(if cw == 0 { "PASSED".into() } else { "FAILED".into() });
        if cw != 0 || spare < spare_th {
            any_prefail_tripped = true;
        }

        // Кельвины для Raw HEX строки 02 (как в CrystalDiskInfo: 44°C -> 317 K = 0x013D)
        let temp_kelvin = if temp > 0 { temp + 273 } else { 0 };

        let nvme_rows: [(&str, &str, &str, String, u64, SmartLevel); 15] = [
            (
                "01",
                "Критическое предупреждение",
                "Битовая маска аварий контроллера NVMe (перегрев, исчерпание резерва, режим только чтения). В норме — 0.",
                fmt_int(cw),
                cw,
                if cw == 0 { SmartLevel::Good } else { SmartLevel::Bad },
            ),
            (
                "02",
                "Составная температура",
                "Текущая температура накопителя NVMe.",
                format!("{temp} °C"),
                temp_kelvin,
                if temp >= 70 {
                    SmartLevel::Bad
                } else if temp >= 60 {
                    SmartLevel::Caution
                } else {
                    SmartLevel::Good
                },
            ),
            (
                "03",
                "Доступный запас резервных блоков",
                "Доля неизрасходованных запасных ячеек флеш-памяти (100 % — полный резерв).",
                format!("{spare} %"),
                spare,
                if spare < spare_th {
                    SmartLevel::Bad
                } else if spare == spare_th {
                    SmartLevel::Caution
                } else {
                    SmartLevel::Good
                },
            ),
            (
                "04",
                "Порог доступного запаса",
                "Минимальный процент резерва, ниже которого контроллер выдаст предупреждение.",
                format!("{spare_th} %"),
                spare_th,
                SmartLevel::Good,
            ),
            (
                "05",
                "Процент использования ресурса",
                "Оценка износа флеш-памяти относительно заявленного ресурса TBW (меньше — лучше).",
                format!("{pct_used} %"),
                pct_used,
                if pct_used >= 100 {
                    SmartLevel::Bad
                } else if pct_used >= 90 {
                    SmartLevel::Caution
                } else {
                    SmartLevel::Good
                },
            ),
            (
                "06",
                "Единицы данных — чтение",
                "Объём прочитанных с накопителя данных (по 512 КБ на единицу).",
                format!("{} ({} ГБ)", fmt_int(du_read), fmt_int(read_gb)),
                du_read,
                SmartLevel::Good,
            ),
            (
                "07",
                "Единицы данных — запись",
                "Объём записанных на накопитель данных (по 512 КБ на единицу).",
                format!("{} ({} ГБ)", fmt_int(du_write), fmt_int(write_gb)),
                du_write,
                SmartLevel::Good,
            ),
            (
                "08",
                "Команды чтения хоста",
                "Общее количество выполненных запросов чтения от операционной системы.",
                fmt_int(host_r),
                host_r,
                SmartLevel::Good,
            ),
            (
                "09",
                "Команды записи хоста",
                "Общее количество выполненных запросов записи от операционной системы.",
                fmt_int(host_w),
                host_w,
                SmartLevel::Good,
            ),
            (
                "0A",
                "Время активности контроллера",
                "Суммарное время обслуживания команд ввода-вывода контроллером.",
                format!("{} мин", fmt_int(busy_m)),
                busy_m,
                SmartLevel::Good,
            ),
            (
                "0B",
                "Включения / отключения",
                "Количество полных циклов включения питания накопителя.",
                format!("{} раз", fmt_int(pcycles)),
                pcycles,
                SmartLevel::Good,
            ),
            (
                "0C",
                "Общее время работы",
                "Количество часов во включённом состоянии.",
                if poh >= 24 {
                    format!("{} ч ({} дн.)", fmt_int(poh), fmt_int(poh / 24))
                } else {
                    format!("{} ч", fmt_int(poh))
                },
                poh,
                SmartLevel::Good,
            ),
            (
                "0D",
                "Небезопасные отключения",
                "Сколько раз питание пропадало без предварительного уведомления контроллера ОС.",
                format!("{} раз", fmt_int(unsafe_sd)),
                unsafe_sd,
                SmartLevel::Good,
            ),
            (
                "0E",
                "Ошибки целостности носителя и данных",
                "Случаи невосстановимых ошибок чтения флеш-памяти (ECC/CRC).",
                fmt_int(media_err),
                media_err,
                SmartLevel::Good,
            ),
            (
                "0F",
                "Записи в журнале ошибок",
                "Число записей в служебном журнале NVMe за всё время работы (включая отклонённые команды ОС).",
                fmt_int(err_log),
                err_log,
                SmartLevel::Good,
            ),
        ];

        for (id_hex, name_ru, hint_ru, human_value, raw_u, level) in nvme_rows {
            let (name_en, hint_en) = nvme_row_en(id_hex);
            s.attributes.push(SmartAttrRow {
                id_hex: id_hex.into(),
                name_ru: name_ru.into(),
                hint_ru: hint_ru.into(),
                name_en: name_en.into(),
                hint_en: hint_en.into(),
                human_value_en: units_to_en(&human_value),
                current: None,
                worst: None,
                thresh: None,
                human_value,
                raw_hex: format!("{raw_u:014X}"),
                level,
            });
        }
        has_data = true;
    }

    // Статус здоровья (для голых USB-флешек / виртуальных дисков фиктивный SCSI passed не считаем)
    if !is_plain_scsi || s.temperature_c.is_some() || s.power_on_hours.is_some() {
        if let Some(h) = v.get("smart_status").and_then(|x| x.get("passed")) {
            s.health = Some(if h.as_bool().unwrap_or(false) {
                "PASSED".into()
            } else {
                "FAILED".into()
            });
            has_data = true;
        } else if s.health.is_none()
            && (has_data || s.temperature_c.is_some() || s.power_on_hours.is_some())
        {
            if let Some(code) = v
                .get("smartctl")
                .and_then(|m| m.get("exit_status"))
                .and_then(|x| x.as_u64())
            {
                if code == 0 {
                    s.health = Some("PASSED".into());
                } else if code & 0x08 != 0 {
                    s.health = Some("FAILED".into());
                }
            }
        }
    }

    if s.temperature_c.is_some() || s.power_on_hours.is_some() {
        has_data = true;
    }

    // Итоговая оценка и понятное резюме на русском (как в CrystalDiskInfo)
    if has_data {
        let r05 = s.reallocated.unwrap_or(0);
        let c5 = s.pending.unwrap_or(0);
        let c6 = s.uncorrectable.unwrap_or(0);
        if s.health.as_deref() == Some("FAILED") || any_prefail_tripped {
            s.verdict_level = SmartLevel::Bad;
            s.verdict_summary_ru = "Критический сбой S.M.A.R.T. (порог надёжности пробит). Срочно скопируй важные данные на другой носитель!".into();
            s.verdict_summary_en = "Critical S.M.A.R.T. failure (reliability threshold tripped). Copy your important data to another drive immediately!".into();
        } else if r05 > 0 || c5 > 0 || c6 > 0 {
            s.verdict_level = SmartLevel::Caution;
            s.verdict_summary_ru = format!(
                "Требует внимания: переназначенных секторов — {}, нестабильных (кандидатов) — {}, неисправимых — {}. Рекомендуется посекторное сканирование и обход битых зон.",
                fmt_int(r05),
                fmt_int(c5),
                fmt_int(c6)
            );
            s.verdict_summary_en = format!(
                "Needs attention: reallocated sectors — {}, pending (candidates) — {}, uncorrectable — {}. A full sector scan and bad-zone isolation is recommended.",
                fmt_int(r05),
                fmt_int(c5),
                fmt_int(c6)
            );
        } else if s.is_nvme {
            let pct = s.health_pct.unwrap_or(100);
            s.verdict_level = if pct <= 10 {
                SmartLevel::Caution
            } else {
                SmartLevel::Good
            };
            if nvme_media_errors > 0 {
                s.verdict_summary_ru = format!(
                    "Накопитель исправен (остаток ресурса {pct} %). В журнале отмечено ошибок среды (0E): {} — при сомнениях запусти проверку чтения.",
                    fmt_int(nvme_media_errors)
                );
                s.verdict_summary_en = format!(
                    "The drive is healthy ({pct}% life left). Media errors (0E) in the log: {} — run a read check if in doubt.",
                    fmt_int(nvme_media_errors)
                );
            } else {
                s.verdict_summary_ru = format!(
                    "Накопитель полностью исправен: остаток ресурса {pct} %, критических предупреждений и ошибок чтения нет."
                );
                s.verdict_summary_en = format!(
                    "The drive is fully healthy: {pct}% life left, no critical warnings or read errors."
                );
            }
        } else {
            s.verdict_level = SmartLevel::Good;
            s.verdict_summary_ru = "По данным S.M.A.R.T. поверхность чистая: переназначенных (05), нестабильных (C5) и неисправимых (C6) секторов — 0.".into();
            s.verdict_summary_en = "According to S.M.A.R.T. the surface is clean: reallocated (05), pending (C5) and uncorrectable (C6) sectors — all 0.".into();
        }
    }

    (s, has_data)
}

/// Кандидаты на smartctl: рядом с exe (наша поставка), стандартная установка, PATH.
fn smartctl_candidates() -> Vec<String> {
    let mut v = Vec::new();
    // Встроенный бандл smartctl (версия 1.0.0): распаковка в %LOCALAPPDATA%,
    // ровно та сборка, с которой проверялась программа — приоритетный путь.
    if let Some(dir) = crate::vendor_bin::extract_bundle() {
        let p = dir.join("smartctl.exe");
        if p.exists() {
            v.push(p.to_string_lossy().to_string());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["smartctl.exe", "smartctl"] {
                let p = dir.join(name);
                if p.exists() {
                    v.push(p.to_string_lossy().to_string());
                }
            }
        }
    }
    #[cfg(windows)]
    {
        let std = std::path::Path::new(r"C:\Program Files\smartmontools\bin\smartctl.exe");
        if std.exists() {
            v.push(std.to_string_lossy().to_string());
        }
    }
    v.push("smartctl".to_string());
    v
}

/// Извлечение `[0xVID:0xPID]` из диагностической строки smartctl (`Unknown USB bridge [0x058f:0x6366]`).
fn extract_usb_vid_pid(messages: &[String]) -> Option<(u16, u16)> {
    for m in messages {
        if let Some(i) = m.find("[0x") {
            let tail = &m[i + 3..];
            if let Some(end) = tail.find(']') {
                let inner = &tail[..end];
                let mut parts = inner.split(":0x");
                if let (Some(vs), Some(ps)) = (parts.next(), parts.next()) {
                    if let (Ok(vid), Ok(pid)) =
                        (u16::from_str_radix(vs, 16), u16::from_str_radix(ps, 16))
                    {
                        return Some((vid, pid));
                    }
                }
            }
        }
    }
    None
}

/// Расшифровка производителя USB-контроллера флешки / картридера по VID и ревизии прошивки.
fn usb_controller_name(vid_pid: Option<(u16, u16)>, rev: Option<&str>) -> Option<String> {
    let is_phison_pmap = rev
        .map(|r| r.eq_ignore_ascii_case("PMAP"))
        .unwrap_or(false);
    match vid_pid {
        Some((vid, pid)) => {
            let vendor = match vid {
                0x0951 => "Kingston",
                0x0781 => "SanDisk",
                0x058F => "Alcor Micro",
                0x13FE => "Phison",
                0x1005 if is_phison_pmap => "Apacer · Phison",
                0x1005 => "Apacer",
                0x090C => "Silicon Motion (SMI)",
                0x8564 => "Transcend",
                0x125F => "ADATA",
                0x0BDA => "Realtek",
                0x05E3 => "Genesys Logic",
                0x152D => "JMicron",
                0x174C => "ASMedia",
                0x1F75 => "Innostor",
                0xABCD | 0x1E3D => "Chipsbank",
                0x048D => "ITE Tech",
                0x04E8 => "Samsung",
                0x0930 => "Toshiba / Kioxia",
                0x0634 | 0x2C02 => "Micron / Crucial",
                0x05DC => "Lexar",
                0x1B1C => "Corsair",
                0x1058 => "Western Digital",
                0x0BC2 => "Seagate",
                0x14CD => "Super Top",
                0x0424 => "Microchip / SMSC",
                0x2109 => "VIA Labs",
                _ if is_phison_pmap => "Phison",
                _ => "USB Mass Storage",
            };
            Some(format!("{vendor} [{vid:04X}:{pid:04X}]"))
        }
        None if is_phison_pmap => Some("Phison (PMAP)".into()),
        None => None,
    }
}

/// Сборка полноценного паспорта и 6 проверок для USB-флешек, картридеров и виртуальных дисков.
fn build_flash_summary(
    base: Option<SmartSummary>,
    vid_pid: Option<(u16, u16)>,
    diag: crate::wininfo::MediaDiag,
) -> SmartSummary {
    let mut s = base.unwrap_or_default();
    s.available = true;
    s.is_nvme = false;
    s.is_flash_fallback = true;
    s.warnings.clear();
    s.messages.clear();
    s.attributes.clear();

    if s.model.is_none() {
        s.model = diag.model.clone();
    }
    if let Some(m) = s.model.clone() {
        // схлопываем двойные пробелы вида "Multiple Card  Reader"
        s.model = Some(m.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    if s.firmware.is_none() {
        s.firmware = diag.revision.clone();
    }
    if s.serial.is_none() {
        s.serial = diag.serial.clone();
    }
    if diag.size_bytes > 0 {
        s.capacity_bytes = Some(diag.size_bytes);
    }

    let model_lc = s.model.as_deref().unwrap_or("").to_lowercase();
    let is_virtual = diag.bus_type == 15 || model_lc.contains("virtual");
    let is_reader = model_lc.contains("reader") || diag.bus_type == 12 || diag.bus_type == 13;

    s.usb_controller_ru = usb_controller_name(vid_pid, s.firmware.as_deref()).or_else(|| {
        if is_virtual {
            Some("Виртуальный контроллер ОС".into())
        } else if diag.bus_type == 7 {
            Some("USB Mass Storage (BOT)".into())
        } else {
            s.model.clone()
        }
    });
    s.usb_controller_en = match usb_controller_name(vid_pid, s.firmware.as_deref()) {
        Some(n) => Some(n),
        None if is_virtual => Some("OS virtual controller".into()),
        None if diag.bus_type == 7 => Some("USB Mass Storage (BOT)".into()),
        None => s.model.clone(),
    };

    s.interface_ru = Some(if is_virtual {
        "Виртуальный диск Windows".into()
    } else if is_reader {
        "USB · Картридер (SCSI)".into()
    } else if diag.bus_type == 7 || diag.removable {
        "USB · Флеш-накопитель".into()
    } else {
        "Прямой блочный доступ".into()
    });
    s.interface_en = Some(if is_virtual {
        "Windows virtual disk".into()
    } else if is_reader {
        "USB · Card reader (SCSI)".into()
    } else if diag.bus_type == 7 || diag.removable {
        "USB · Flash drive".into()
    } else {
        "Direct block access".into()
    });

    s.standard_ru = Some(if is_virtual {
        "Виртуальный блочный носитель".into()
    } else if is_reader {
        "Карта памяти (SD / microSD)".into()
    } else {
        "Съёмный флеш-накопитель".into()
    });
    s.standard_en = Some(if is_virtual {
        "Virtual block device".into()
    } else if is_reader {
        "Memory card (SD / microSD)".into()
    } else {
        "Removable flash drive".into()
    });

    s.volume_label_ru = match (diag.letters.is_empty(), &diag.vol_label) {
        (false, Some(lbl)) => Some(format!("{} ({lbl})", diag.letters)),
        (false, None) => Some(diag.letters.clone()),
        (true, Some(lbl)) => Some(lbl.clone()),
        (true, None) => Some("Без буквы".into()),
    };
    s.volume_label_en = match (diag.letters.is_empty(), &diag.vol_label) {
        (false, Some(lbl)) => Some(format!("{} ({lbl})", diag.letters)),
        (false, None) => Some(diag.letters.clone()),
        (true, Some(lbl)) => Some(lbl.clone()),
        (true, None) => Some("No letter".into()),
    };

    s.partition_fs_ru = match (&diag.part_scheme, &diag.vol_fs) {
        (Some(ps), Some(fs)) => Some(format!("{ps} · {fs}")),
        (Some(ps), None) => Some(ps.clone()),
        (None, Some(fs)) => Some(fs.clone()),
        (None, None) => Some("—".into()),
    };

    s.write_status_ru = match diag.writable {
        Some(true) => Some("Разрешена".into()),
        Some(false) => Some("Только чтение (Lock)!".into()),
        None => Some("Не определено".into()),
    };
    s.write_status_en = match diag.writable {
        Some(true) => Some("Allowed".into()),
        Some(false) => Some("Read-only (Lock)!".into()),
        None => Some("Not determined".into()),
    };

    s.vol_free_ru = match (diag.vol_free_bytes, diag.vol_total_bytes) {
        (Some(fb), Some(tb)) if tb > 0 => {
            let pct = ((fb as f64 / tb as f64) * 100.0).round() as u64;
            Some(format!("{} ({pct} %)", fmt_decimal_gb(fb)))
        }
        _ => Some("—".into()),
    };
    s.vol_free_en = match (diag.vol_free_bytes, diag.vol_total_bytes) {
        (Some(fb), Some(tb)) if tb > 0 => {
            let pct = ((fb as f64 / tb as f64) * 100.0).round() as u64;
            Some(format!(
                "{} ({pct} %)",
                fmt_decimal_gb(fb).replace(" ГБ", " GB").replace(',', ".")
            ))
        }
        _ => Some("—".into()),
    };

    let sec_sz = diag.sector_size.max(512);
    let total_sectors = s.capacity_bytes.unwrap_or(0) / sec_sz;
    if total_sectors > 0 {
        s.total_sectors_ru = Some(format!("{} (по {sec_sz} Б)", fmt_int(total_sectors)));
        s.total_sectors_en = Some(format!("{} (× {sec_sz} B)", fmt_int(total_sectors)));
    }

    // Средний / максимальный отклик чтения по 3 проверочным точкам
    let mut samples = Vec::new();
    for x in [diag.read_start_ms, diag.read_mid_ms, diag.read_end_ms].into_iter().flatten() {
        samples.push(x);
    }
    if !samples.is_empty() {
        let avg = samples.iter().sum::<f64>() / samples.len() as f64;
        s.read_latency_ms = Some(avg);
    }

    // Формируем 6 наглядных строк экспресс-диагностики
    let ctrl_str = s
        .usb_controller_ru
        .clone()
        .unwrap_or_else(|| "Отвечает".into());
    let vid_pid_u64 = vid_pid
        .map(|(v, p)| ((v as u64) << 16) | (p as u64))
        .unwrap_or(1);
    s.attributes.push(SmartAttrRow {
        id_hex: "01".into(),
        name_ru: "Связь с контроллером носителя".into(),
        hint_ru: "Проверка ответа USB/SCSI-контроллера и чтения дескриптора устройства.".into(),
        name_en: "Media controller link".into(),
        hint_en: "Checks the USB/SCSI controller response and reads the device descriptor.".into(),
        current: None,
        worst: None,
        thresh: None,
        human_value_en: format!(
            "OK · {}",
            usb_controller_name(vid_pid, s.firmware.as_deref())
                .unwrap_or_else(|| "Responding".to_string())
        ),
        human_value: format!("ОК · {ctrl_str}"),
        raw_hex: format!("{vid_pid_u64:014X}"),
        level: SmartLevel::Good,
    });

    let (wr_lvl, wr_txt, wr_txt_en, wr_raw) = match diag.writable {
        Some(true) => (SmartLevel::Good, "Запись разрешена".to_string(), "Writing allowed".to_string(), 0u64),
        Some(false) if is_virtual => (
            SmartLevel::Good,
            "Только чтение (режим вирт. диска)".to_string(),
            "Read-only (virtual disk mode)".to_string(),
            1,
        ),
        Some(false) => (
            SmartLevel::Caution,
            "Заблокирована (Read-Only)!".to_string(),
            "Locked (Read-Only)!".to_string(),
            1,
        ),
        None => (SmartLevel::Unknown, "Не определено".to_string(), "Not determined".to_string(), 0),
    };
    s.attributes.push(SmartAttrRow {
        id_hex: "02".into(),
        name_ru: "Защита от записи (Read-Only)".into(),
        hint_ru: "Режим только для чтения может быть вызван защитой, настройками системы или неисправностью. У SD-карты проверь переключатель блокировки.".into(),
        name_en: "Write protection (Read-Only)".into(),
        hint_en: "Read-only mode can come from write protection, system settings, or a fault. For an SD card check the lock switch.".into(),
        current: None,
        worst: None,
        thresh: None,
        human_value_en: wr_txt_en,
        human_value: wr_txt,
        raw_hex: format!("{wr_raw:014X}"),
        level: wr_lvl,
    });

    let fmt_probe = |ms_opt: Option<f64>, extra: Option<&str>, has_err: bool| -> (SmartLevel, String, u64) {
        match ms_opt {
            Some(ms) => {
                let us = (ms * 1000.0).round() as u64;
                let lvl = if ms >= 200.0 {
                    SmartLevel::Caution
                } else {
                    SmartLevel::Good
                };
                let ms_ru = format!("{:.2} мс", ms).replace('.', ",");
                let txt = match extra {
                    Some(ex) if !ex.is_empty() => format!("ОК · {ms_ru} ({ex})"),
                    _ => format!("ОК · {ms_ru}"),
                };
                (lvl, txt, us)
            }
            None if has_err => (SmartLevel::Bad, "ОШИБКА ЧТЕНИЯ!".into(), 0xffff_ffff),
            None => (SmartLevel::Caution, "Нет носителя / 0 байт".into(), 0),
        }
    };
    let fmt_probe_en = |ms_opt: Option<f64>, extra: Option<&str>, has_err: bool| -> String {
        match ms_opt {
            Some(ms) => {
                let ms_s = format!("{ms:.2} ms");
                match extra {
                    Some(ex) if !ex.is_empty() => format!("OK · {ms_s} ({ex})"),
                    _ => format!("OK · {ms_s}"),
                }
            }
            None if has_err => "READ ERROR!".into(),
            None => "No media / 0 bytes".into(),
        }
    };

    let has_err = diag.read_error.is_some();
    let (l3, t3, r3) = fmt_probe(diag.read_start_ms, diag.part_scheme.as_deref(), has_err);
    s.attributes.push(SmartAttrRow {
        id_hex: "03".into(),
        name_ru: "Чтение начала памяти (сектор 0)".into(),
        hint_ru: "Прямое чтение первых 4 КБ носителя (таблица разделов MBR/GPT и загрузочный сектор).".into(),
        name_en: "Read start of media (sector 0)".into(),
        hint_en: "Direct read of the first 4 kB of media (MBR/GPT partition tables and boot sector).".into(),
        current: None,
        worst: None,
        thresh: None,
        human_value_en: fmt_probe_en(diag.read_start_ms, diag.part_scheme.as_deref(), has_err),
        human_value: t3,
        raw_hex: format!("{r3:014X}"),
        level: l3,
    });

    let (l4, t4, r4) = fmt_probe(diag.read_mid_ms, None, has_err);
    s.attributes.push(SmartAttrRow {
        id_hex: "04".into(),
        name_ru: "Чтение середины области памяти".into(),
        hint_ru: "Контрольное чтение блока в середине адресного пространства флеш-памяти.".into(),
        name_en: "Read middle of media".into(),
        hint_en: "Test read of a block in the middle of the flash address space.".into(),
        current: None,
        worst: None,
        thresh: None,
        human_value_en: fmt_probe_en(diag.read_mid_ms, None, has_err),
        human_value: t4,
        raw_hex: format!("{r4:014X}"),
        level: l4,
    });

    let (l5, t5, r5) = fmt_probe(diag.read_end_ms, None, has_err);
    s.attributes.push(SmartAttrRow {
        id_hex: "05".into(),
        name_ru: "Чтение конца области памяти".into(),
        hint_ru: "Чтение одного блока в конце носителя. Эта проверка не выявляет надёжно поддельный объём.".into(),
        name_en: "Read end of media".into(),
        hint_en: "Reads a single block at the end of the media. This check does not reliably catch fake capacity.".into(),
        current: None,
        worst: None,
        thresh: None,
        human_value_en: fmt_probe_en(diag.read_end_ms, None, has_err),
        human_value: t5,
        raw_hex: format!("{r5:014X}"),
        level: l5,
    });

    let vol_row_txt = match (&diag.vol_fs, diag.vol_free_bytes, diag.vol_total_bytes) {
        (Some(fs), Some(fb), Some(tb)) if tb > 0 => {
            format!("{fs} · свободно {} из {}", fmt_decimal_gb(fb), fmt_decimal_gb(tb))
        }
        (Some(fs), _, _) => fs.clone(),
        _ if s.capacity_bytes.unwrap_or(0) > 0 => {
            format!("Сырой объём {}", fmt_decimal_gb(s.capacity_bytes.unwrap_or(0)))
        }
        _ => "Карта памяти не вставлена".into(),
    };
    let vol_row_txt_en = match (&diag.vol_fs, diag.vol_free_bytes, diag.vol_total_bytes) {
        (Some(fs), Some(fb), Some(tb)) if tb > 0 => {
            format!(
                "{fs} · free {} of {}",
                fmt_decimal_gb(fb).replace(" ГБ", " GB").replace(',', "."),
                fmt_decimal_gb(tb).replace(" ГБ", " GB").replace(',', ".")
            )
        }
        (Some(fs), _, _) => fs.clone(),
        _ if s.capacity_bytes.unwrap_or(0) > 0 => {
            format!(
                "Raw capacity {}",
                fmt_decimal_gb(s.capacity_bytes.unwrap_or(0)).replace(" ГБ", " GB").replace(',', ".")
            )
        }
        _ => "No memory card inserted".into(),
    };
    s.attributes.push(SmartAttrRow {
        id_hex: "06".into(),
        name_ru: "Том и файловая система".into(),
        hint_ru: "Сведения о смонтированном разделе Windows и свободном месте.".into(),
        name_en: "Volume and file system".into(),
        hint_en: "Details of the mounted Windows partition and free space.".into(),
        current: None,
        worst: None,
        thresh: None,
        human_value_en: vol_row_txt_en,
        human_value: vol_row_txt,
        raw_hex: format!("{:014X}", diag.vol_free_bytes.unwrap_or(0)),
        level: SmartLevel::Good,
    });

    // Итоговый вердикт
    if s.capacity_bytes.unwrap_or(0) == 0 {
        s.verdict_level = SmartLevel::Caution;
        s.health = None;
        s.verdict_summary_ru = "Устройство определяется системой, но объём равен 0 байт (вероятно, в картридер не вставлена карта памяти).".into();
        s.verdict_summary_en = "The device is detected but its capacity is 0 bytes (probably no memory card in the reader).".into();
    } else if let Some(err) = &diag.read_error {
        s.verdict_level = SmartLevel::Bad;
        s.health = Some("FAILED".into());
        s.verdict_summary_ru = format!(
            "Ошибка чтения уже при экспресс-проверке ({err})! Сохрани доступные файлы и запусти шаг 2 «Сканирование»."
        );
        s.verdict_summary_en = format!(
            "Read error already during the express check ({err})! Save the accessible files and run step 2 “Scan”."
        );
    } else if diag.writable == Some(false) && !is_virtual {
        s.verdict_level = SmartLevel::Caution;
        s.health = Some("PASSED".into());
        s.verdict_summary_ru = "Носитель защищён от записи. У SD-карты проверь переключатель; причиной также могут быть настройки или неисправность.".into();
        s.verdict_summary_en = "The media is write-protected. For an SD card check the switch; settings or a fault can also be the cause.".into();
    } else {
        s.verdict_level = SmartLevel::Good;
        s.health = Some("PASSED".into());
        s.verdict_summary_ru = "Чтение трёх участков прошло без ошибок. Износ и температура не определены: устройство не предоставило данные S.M.A.R.T. Проверка не заменяет полное сканирование.".into();
        s.verdict_summary_en = "Reading three regions finished without errors. Wear and temperature are unknown: the device provided no S.M.A.R.T. data. This check does not replace a full scan.".into();
    }

    s
}

/// Демонстрационные снимки для headless-проверки вёрстки (`BADSECTOR_TEST_SMART=nvme|ata|flash`).
pub fn demo_smart(kind: &str) -> SmartSummary {
    if kind == "flash" {
        return build_flash_summary(
            Some(SmartSummary {
                available: true,
                model: Some("Multiple Card Reader".into()),
                firmware: Some("1.00".into()),
                ..Default::default()
            }),
            Some((0x058F, 0x6366)),
            crate::wininfo::MediaDiag {
                model: Some("Multiple Card Reader".into()),
                revision: Some("1.00".into()),
                serial: Some("058F63666433".into()),
                bus_type: 7,
                removable: true,
                writable: Some(true),
                size_bytes: 7_744_782_336,
                sector_size: 512,
                part_scheme: Some("MBR".into()),
                letters: "E:".into(),
                vol_label: None,
                vol_fs: Some("FAT32".into()),
                vol_total_bytes: Some(7_723_810_816),
                vol_free_bytes: Some(7_360_622_592),
                read_start_ms: Some(0.68),
                read_mid_ms: Some(0.74),
                read_end_ms: Some(0.79),
                read_error: None,
            },
        );
    }
    if kind == "nvme" {
        let j = r#"{
            "device": {"name": "/dev/pd0", "protocol": "NVMe", "type": "nvme"},
            "model_name": "NX-512",
            "serial_number": "0003570003410",
            "firmware_version": "SN09843",
            "user_capacity": {"bytes": 512110190592},
            "nvme_version": {"string": "1.4"},
            "smart_status": {"passed": true},
            "temperature": {"current": 43},
            "power_cycle_count": 2243,
            "power_on_time": {"hours": 7081},
            "nvme_smart_health_information_log": {
                "critical_warning": 0, "temperature": 43,
                "available_spare": 100, "available_spare_threshold": 1,
                "percentage_used": 7,
                "data_units_read": 83569324, "data_units_written": 54937380,
                "host_reads": 736752812, "host_writes": 505090145,
                "controller_busy_time": 2924, "power_cycles": 2243,
                "power_on_hours": 7081, "unsafe_shutdowns": 311,
                "media_errors": 2, "num_err_log_entries": 4812
            }
        }"#;
        parse_smart_json(j).0
    } else {
        let j = r#"{
            "device": {"name": "/dev/pd5", "protocol": "ATA", "type": "sat"},
            "model_family": "Toshiba 2.5\" HDD MQ01ABD...",
            "model_name": "TOSHIBA MQ01ABD032",
            "serial_number": "72M3C6VYT",
            "firmware_version": "AX001F",
            "user_capacity": {"bytes": 320072933376},
            "rotation_rate": 5400,
            "form_factor": {"name": "2.5 inches"},
            "ata_version": {"string": "ATA8-ACS"},
            "sata_version": {"string": "SATA 2.6"},
            "interface_speed": {"max": {"string": "3.0 Gb/s"}, "current": {"string": "1.5 Gb/s"}},
            "ata_smart_data": {"capabilities": {"self_tests_supported": true}},
            "ata_sct_capabilities": {"value": 61},
            "smart_status": {"passed": true},
            "temperature": {"current": 30},
            "power_on_time": {"hours": 1508},
            "power_cycle_count": 1538,
            "ata_smart_attributes": {"table": [
                {"id": 1, "name": "Raw_Read_Error_Rate", "value": 100, "worst": 100, "thresh": 50, "raw": {"value": 0, "string": "0"}},
                {"id": 2, "name": "Throughput_Performance", "value": 100, "worst": 100, "thresh": 50, "raw": {"value": 0, "string": "0"}},
                {"id": 3, "name": "Spin_Up_Time", "value": 100, "worst": 100, "thresh": 1, "raw": {"value": 1147, "string": "1147"}},
                {"id": 4, "name": "Start_Stop_Count", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 1974, "string": "1974"}},
                {"id": 5, "name": "Reallocated_Sector_Ct", "value": 100, "worst": 100, "thresh": 50, "raw": {"value": 0, "string": "0"}},
                {"id": 7, "name": "Seek_Error_Rate", "value": 100, "worst": 100, "thresh": 50, "raw": {"value": 0, "string": "0"}},
                {"id": 8, "name": "Seek_Time_Performance", "value": 100, "worst": 100, "thresh": 50, "raw": {"value": 0, "string": "0"}},
                {"id": 9, "name": "Power_On_Hours", "value": 97, "worst": 97, "thresh": 0, "raw": {"value": 1508, "string": "1508"}},
                {"id": 10, "name": "Spin_Retry_Count", "value": 139, "worst": 100, "thresh": 30, "raw": {"value": 0, "string": "0"}},
                {"id": 12, "name": "Power_Cycle_Count", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 1538, "string": "1538"}},
                {"id": 191, "name": "G-Sense_Error_Rate", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 143, "string": "143"}},
                {"id": 192, "name": "Power-Off_Retract_Count", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 180, "string": "180"}},
                {"id": 193, "name": "Load_Cycle_Count", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 5570, "string": "5570"}},
                {"id": 194, "name": "Temperature_Celsius", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 244813463582, "string": "30 (Min/Max 5/57)"}},
                {"id": 196, "name": "Reallocated_Event_Count", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 0, "string": "0"}},
                {"id": 197, "name": "Current_Pending_Sector", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 0, "string": "0"}},
                {"id": 198, "name": "Offline_Uncorrectable", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 0, "string": "0"}},
                {"id": 199, "name": "UDMA_CRC_Error_Count", "value": 200, "worst": 200, "thresh": 0, "raw": {"value": 0, "string": "0"}}
            ]}
        }"#;
        parse_smart_json(j).0
    }
}

/// Запустить `smartctl -a --json <disk>` и разобрать ответ.
pub fn check_smart(disk_path: &Path) -> Result<SmartSummary> {
    if let Ok(kind) = std::env::var("BADSECTOR_TEST_SMART") {
        if !kind.is_empty() {
            return Ok(demo_smart(&kind));
        }
    }

    let targets = device_targets(disk_path);
    let modes: &[&[&str]] = &[&[], &["-d", "sat,12"], &["-d", "sat"], &["-d", "scsi"]];
    let candidates = smartctl_candidates();
    let mut best: Option<SmartSummary> = None;
    let mut usb_vid_pid: Option<(u16, u16)> = None;

    for cand in &candidates {
        let mut cand_ran = false;
        for target in &targets {
            let mut target_understood = false;
            for extra in modes {
                let Some(text) = run_smartctl(cand, target, extra) else {
                    continue;
                };
                cand_ran = true;
                let (parsed, has_data) = parse_smart_json(&text);
                if usb_vid_pid.is_none() {
                    usb_vid_pid = extract_usb_vid_pid(&parsed.messages);
                }
                if has_data {
                    return finish(parsed);
                }
                if parsed.model.is_some() {
                    target_understood = true;
                    best = Some(parsed);
                } else if best.is_none() {
                    best = Some(parsed);
                }
            }
            if target_understood {
                break;
            }
        }
        if cand_ran {
            break;
        }
    }

    // Аппаратной таблицы S.M.A.R.T. нет (USB-флешка, картридер, виртуальный диск или образ) —
    // проводим прямую диагностику контроллера, защиты от записи, тома и 3 точек чтения!
    let diag = crate::wininfo::probe_media_diag(disk_path);
    if best.is_some() || diag.size_bytes > 0 || diag.model.is_some() {
        return Ok(build_flash_summary(best, usb_vid_pid, diag));
    }

    Ok(SmartSummary {
        available: false,
        warnings: vec![
            "Не удалось опросить носитель (проверь подключение и запуск от имени администратора).".into(),
        ],
        ..Default::default()
    })
}

fn finish(mut s: SmartSummary) -> Result<SmartSummary> {
    if let Some(p) = s.pending {
        if p > 0 {
            s.warnings.push(format!(
                "Нестабильные сектора (C5 = {}): ожидают переназначения или чтения с повтором.",
                fmt_int(p)
            ));
            s.warnings_en.push(format!(
                "Unstable sectors (C5 = {}): pending reallocation or retry read.",
                fmt_int(p)
            ));
        }
    }
    if let Some(u) = s.uncorrectable {
        if u > 0 {
            s.warnings.push(format!(
                "Неисправимые ошибки секторов (C6 = {}): эти сектора не читаются.",
                fmt_int(u)
            ));
            s.warnings_en.push(format!(
                "Uncorrectable sector errors (C6 = {}): these sectors cannot be read.",
                fmt_int(u)
            ));
        }
    }
    if let Some(r) = s.reallocated {
        if r > 0 {
            s.warnings.push(format!(
                "Переназначенные сектора (05 = {}): часть резервной области уже израсходована.",
                fmt_int(r)
            ));
            s.warnings_en.push(format!(
                "Reallocated sectors (05 = {}): part of the spare area is already used up.",
                fmt_int(r)
            ));
        }
    }
    if s.health.as_deref() == Some("FAILED") {
        s.warnings.push(
            "Критический статус S.M.A.R.T. = ПЛОХО. Не храни на этом диске важные данные!".into(),
        );
        s.warnings_en.push(
            "S.M.A.R.T. status is critical = BAD. Do not keep important data on this disk!".into(),
        );
    }
    Ok(s)
}

/// Вывод S.M.A.R.T. в консоль полностью на русском языке (в стиле CrystalDiskInfo).
pub fn print_smart(s: &SmartSummary) {
    println!("=== Паспорт и S.M.A.R.T. накопителя ===");
    if !s.available {
        for w in &s.warnings {
            println!("  {w}");
        }
        return;
    }
    if let Some(m) = &s.model {
        let cap = s.capacity_bytes.map(|b| format!("  ({})", fmt_decimal_gb(b))).unwrap_or_default();
        println!("  Модель:             {m}{cap}");
    }
    if !s.has_data() {
        for w in &s.warnings {
            println!("  ⚠️  {w}");
        }
        return;
    }
    let pct = s.health_pct.map(|p| format!(" ({p} %)")).unwrap_or_default();
    println!("  Техсостояние:       {}{}", s.verdict_word_ru(), pct);
    if let Some(t) = s.temperature_c {
        println!("  Температура:        {t} °C");
    } else if let Some(ms) = s.read_latency_ms {
        println!("  Отклик чтения:      {:.2} мс (температура не определена)", ms);
    }
    if let Some(ctrl) = &s.usb_controller_ru {
        println!("  Контроллер:         {ctrl}");
    }
    if let Some(fw) = &s.firmware {
        println!("  Прошивка:           {fw}");
    }
    if let Some(sn) = &s.serial {
        println!("  Серийный номер:     {sn}");
    }
    if let Some(iface) = &s.interface_ru {
        println!("  Интерфейс:          {iface}");
    }
    if let Some(ws) = &s.write_status_ru {
        println!("  Защита записи:      {ws}");
    }
    if let Some(pfs) = &s.partition_fs_ru {
        println!("  Разметка и ФС:      {pfs}");
    }
    if let Some(vf) = &s.vol_free_ru {
        println!("  Свободно на томе:   {vf}");
    }
    if let Some(mode) = &s.transfer_mode_ru {
        println!("  Режим передачи:     {mode}");
    }
    if let Some(rot) = &s.rotation_ru {
        println!("  Скорость вращения:  {rot}");
    }
    if let Some(pc) = s.power_cycles {
        println!("  Число включений:    {} раз", fmt_int(pc));
    }
    if let Some(poh) = s.power_on_hours {
        println!("  Общее время работы: {} ч", fmt_int(poh));
    }
    if let Some(rg) = s.host_reads_gb {
        println!("  Всего прочитано:    {} ГБ", fmt_int(rg));
    }
    if let Some(wg) = s.host_writes_gb {
        println!("  Всего записано:     {} ГБ", fmt_int(wg));
    }
    if !s.verdict_summary_ru.is_empty() {
        println!("  Резюме:             {}", s.verdict_summary_ru);
    }
    if !s.attributes.is_empty() {
        println!("\n  ID  Атрибут                                       Текущ. Худш. Порог  Значение");
        println!("  --------------------------------------------------------------------------------------");
        for r in &s.attributes {
            let mark = match r.level {
                SmartLevel::Good => "●",
                SmartLevel::Caution => "▲",
                SmartLevel::Bad => "✖",
                SmartLevel::Unknown => "·",
            };
            let cur = r.current.map(|x| format!("{x:>5}")).unwrap_or_else(|| "    —".into());
            let wst = r.worst.map(|x| format!("{x:>5}")).unwrap_or_else(|| "    —".into());
            let thr = r.thresh.map(|x| format!("{x:>5}")).unwrap_or_else(|| "    —".into());
            println!(
                "  {mark} {} {:<44} {cur} {wst} {thr}  {}",
                r.id_hex, r.name_ru, r.human_value
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R36: номер ATA-спецификации из строки ata_version.
    #[test]
    fn r36_ata_major_version() {
        assert_eq!(ata_major_version("ATA/ATAPI-7 T13/1532D revision 1"), Some(7));
        assert_eq!(ata_major_version("ATA/ATAPI-5 T13/1321D revision 1"), Some(5));
        assert_eq!(ata_major_version("ATA8-ACS"), Some(8));
        assert_eq!(ata_major_version("ATA-6"), Some(6));
        assert_eq!(ata_major_version(""), None);
    }

    /// R36: линия ATA — sata_version ⇒ SATA; ATA-5 и старше ⇒ PATA;
    /// ATA-8+ ⇒ SATA.
    #[test]
    fn r36_sata_link() {
        assert_eq!(sata_link(true, Some("ATA/ATAPI-5"), "X"), Some(true));
        assert_eq!(
            sata_link(false, Some("ATA/ATAPI-5 T13/1321D"), "ST340016A"),
            Some(false)
        );
        assert_eq!(sata_link(false, Some("ATA8-ACS"), "X"), Some(true));
        assert_eq!(sata_link(false, None, "X"), Some(false));
    }

    /// R37: суффиксы моделей эпохи ATA-6/7 различают SATA и PATA.
    #[test]
    fn r37_model_hints() {
        // Док-станция юзера: Hitachi — SATA-вариант, ST — PATA.
        assert_eq!(model_hints_sata("Hitachi HTS541616J9SA00"), Some(true));
        assert_eq!(model_hints_sata("HTS541616J9AT00"), Some(false));
        assert_eq!(model_hints_sata("ST340016A"), Some(false));
        assert_eq!(model_hints_sata("ST3250820AS"), Some(true));
        assert_eq!(model_hints_sata("HDS721616PLAT20"), Some(false));
        assert_eq!(model_hints_sata("HDS722525VLSA80"), Some(true));
        assert_eq!(model_hints_sata("WD800JD"), Some(true));
        assert_eq!(model_hints_sata("WD800JB"), Some(false));
        assert_eq!(model_hints_sata("6Y080M0"), Some(true));
        assert_eq!(model_hints_sata("6Y080L0"), Some(false));
        assert_eq!(model_hints_sata("Kingston DataTraveler"), None);
    }

    /// R36: smartctl с ATA-5 диском за SAT-мостом — «USB (SAT · PATA/IDE)».
    #[test]
    fn r36_interface_pata_over_sat() {
        let j = r#"{
            "device": {"protocol": "ATA", "type": "sat"},
            "model_name": "ST340016A",
            "serial_number": "3HS375SJ",
            "ata_version": {"string": "ATA/ATAPI-5 T13/1321D revision 1"},
            "smart_status": {"passed": true}
        }"#;
        // Hitachi ATA-7 без строки SATA: SA-суффикс ⇒ SATA (док-станция юзера).
        let j2 = r#"{
            "device": {"protocol": "ATA", "type": "sat"},
            "model_name": "Hitachi HTS541616J9SA00",
            "ata_version": {"string": "ATA/ATAPI-7 T13/1532D revision 1"},
            "smart_status": {"passed": true}
        }"#;
        assert_eq!(
            parse_smart_json(j2).0.interface_ru.as_deref(),
            Some("USB (SAT · Serial ATA)")
        );
        // AT-суффикс того же семейства — PATA.
        let j3 = r#"{
            "device": {"protocol": "ATA", "type": "sat"},
            "model_name": "HTS541616J9AT00",
            "ata_version": {"string": "ATA/ATAPI-7 T13/1532D revision 1"},
            "smart_status": {"passed": true}
        }"#;
        assert_eq!(
            parse_smart_json(j3).0.interface_ru.as_deref(),
            Some("USB (SAT · PATA/IDE)")
        );
        let (s, _ok) = parse_smart_json(j);
        assert_eq!(s.interface_ru.as_deref(), Some("USB (SAT · PATA/IDE)"));
    }

    use super::*;

    #[test]
    fn parse_ata_json() {
        let j = r#"{
            "device": {"protocol": "ATA", "type": "sat"},
            "model_name": "TOSHIBA MQ01ABD032",
            "serial_number": "72M3C6VYT",
            "firmware_version": "AX001F",
            "smart_status": {"passed": true},
            "temperature": {"current": 31},
            "power_on_time": {"hours": 1508},
            "ata_smart_attributes": {"table": [
                {"id": 5, "name": "Reallocated_Sector_Ct", "value": 100, "worst": 100, "thresh": 50, "raw": {"value": 12, "string": "12"}},
                {"id": 9, "name": "Power_On_Hours", "value": 97, "worst": 97, "thresh": 0, "raw": {"value": 1508, "string": "1508"}},
                {"id": 194, "name": "Temperature_Celsius", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 244813463583, "string": "31 (Min/Max 5/57)"}},
                {"id": 197, "name": "Current_Pending_Sector", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 3, "string": "3"}},
                {"id": 198, "name": "Offline_Uncorrectable", "value": 100, "worst": 100, "thresh": 0, "raw": {"value": 0, "string": "0"}}
            ]}
        }"#;
        let (s, has) = parse_smart_json(j);
        assert!(has);
        assert_eq!(s.model.as_deref(), Some("TOSHIBA MQ01ABD032"));
        assert_eq!(s.verdict_level, SmartLevel::Caution);
        assert_eq!(s.reallocated, Some(12));
        assert_eq!(s.pending, Some(3));
        assert_eq!(s.temperature_c, Some(31));
        assert_eq!(s.temp_min_c, Some(5));
        assert_eq!(s.temp_max_c, Some(57));
        assert_eq!(s.attributes.len(), 5);
        assert_eq!(s.attributes[0].name_ru, "Переназначенные сектора");
    }

    #[test]
    fn parse_nvme_json() {
        let j = r#"{
            "device": {"protocol": "NVMe", "type": "nvme"},
            "model_name": "NX-512",
            "nvme_smart_health_information_log": {
                "critical_warning": 0,
                "temperature": 44,
                "available_spare": 100,
                "available_spare_threshold": 1,
                "percentage_used": 7,
                "data_units_read": 83569325,
                "data_units_written": 54935465,
                "power_cycles": 2243,
                "power_on_hours": 7081
            }
        }"#;
        let (s, has) = parse_smart_json(j);
        assert!(has);
        assert!(s.is_nvme);
        assert_eq!(s.verdict_level, SmartLevel::Good);
        assert_eq!(s.health_pct, Some(93));
        assert_eq!(s.host_reads_gb, Some(39848));
        assert_eq!(s.host_writes_gb, Some(26195));
        assert_eq!(s.attributes.len(), 15);
    }

    #[test]
    fn parse_error_json() {
        let j = r#"{
            "smartctl": {
                "messages": [{"string": "/dev/pd5: Unable to detect device type"}],
                "exit_status": 2
            }
        }"#;
        let (s, has) = parse_smart_json(j);
        assert!(!has);
        assert!(!s.has_data());
        assert_eq!(s.messages, vec!["/dev/pd5: Unable to detect device type"]);
    }

    #[test]
    fn physical_drive_targets_translate_to_cygwin_pd() {
        let t = device_targets(Path::new(r"\\.\PhysicalDrive5"));
        assert_eq!(t, vec!["/dev/pd5", r"\\.\PhysicalDrive5"]);
    }
}

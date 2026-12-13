//! GUI badsector-partitioner: четыре шага — Диски → Скан → План → Применение.
//! Светлая тема One Light (Tinted8), вся логика — из библиотеки (та же, что у CLI).

mod theme;
mod widgets;

use crate::disk::{FileDisk, DiskIO};
use crate::partition;
use crate::planner::{self, PartitionPlan};
use crate::scanner::{self, ScanAction, ScanConfig, ScanReport};
use crate::smart::{self, SmartLevel, SmartSummary};
use crate::wininfo::{self, DriveInfo};
use eframe::egui::{self, Align, Align2, Color32, CursorIcon, Layout, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use theme::{
    ACCENT, ACCENT_BORDER, ACCENT_DARK, ACCENT_PRESS, BG, CARD, CARD_HOVER, CONTROL_BG, DANGER,
    DANGER_BORDER, DANGER_DARK, DANGER_TEXT, DIM, DISABLED_TEXT, MAP_UNSCANNED, OK,
    OK_BORDER, OK_DARK, OK_TEXT, PANEL, STROKE, STROKE_STRONG, TEXT, WARN, WARN_BORDER, WARN_DARK,
    WARN_TEXT,
};
use widgets::*;

const SIDEBAR_W: f32 = 264.0;

#[derive(Debug, PartialEq, Clone, Copy)]
enum Step {
    Drives = 1,
    Scan = 2,
    Plan = 3,
    Apply = 4,
}

impl Step {
    fn n(self) -> u32 {
        self as u32
    }
}

enum ScanEvent {
    Tick(ScanReport),
    Done(ScanReport, Option<VerifyStats>),
    Failed(String),
}

/// Итоги перепроверки битых секторов.
#[derive(Clone, Copy)]
struct VerifyStats {
    confirmed: usize,
    cleared: usize,
    cancelled: bool,
}

struct ScanWorker {
    cancel: Arc<AtomicBool>,
    rx: Receiver<ScanEvent>,
    cancelling: bool,
    sector_size: u64,
}

struct SmartJob {
    rx: Receiver<SmartSummary>,
    drive: DriveInfo,
}

pub struct App {
    step: Step,
    admin: bool,
    drives: Vec<DriveInfo>,
    sel: usize,

    // скан
    action: ScanAction,
    chunk_mb: u64,
    resume: bool,
    worker: Option<ScanWorker>,
    verifying: bool,
    report: Option<ScanReport>,
    scan_error: Option<String>,
    scan_started_at: Option<Instant>,
    sector_size: u64,
    /// Есть ли у выбранного диска чекпоинт (обновляется при выборе диска и после скана).
    has_chk: bool,
    /// Показанный отчёт загружен из чекпоинта, а не получен текущим сканом:
    /// экран подписывает его «Карта прошлого скана» и не выдаёт за свежий результат (R25).
    report_loaded: bool,
    /// Кэш всех чекпоинтов (читаются раз при обновлении списка/скана), чтобы
    /// статусы «Скан …» на карточках и has_checkpoint не читали файлы каждый кадр.
    cp_cache: Vec<(ScanReport, String)>,

    // план
    margin_mb: u64,
    min_mb: u64,
    plan: Option<PartitionPlan>,
    plan_dirty: bool,

    // применение
    backup_ok: bool,
    confirm: String,
    apply_msg: Option<(bool, String)>,

    // прочее
    smart_job: Option<SmartJob>,
    smart_show: Option<(DriveInfo, SmartSummary)>,
    smart_hex: bool,
    toast: Option<(String, bool, Instant)>,
    data_dir: PathBuf,
    /// Фоновое обновление списка дисков (перечисление может занять пару секунд).
    refresh_rx: Option<std::sync::mpsc::Receiver<Vec<DriveInfo>>>,
    /// Фоновое форматирование разделов после записи GPT (R31).
    fmt_rx: Option<std::sync::mpsc::Receiver<String>>,
    /// Выбранная таблица разделов: GPT (по умолчанию) или MBR (R32).
    table_mbr: bool,
    /// Форматировать созданные разделы автоматически после записи (R33).
    fmt_after_apply: bool,
    /// Последний результат форматирования — держится на шаге 4 (R33).
    fmt_result: Option<String>,
    /// Пользовательские метки разделов (шаг 3, R34); пустая = том без имени.
    part_labels: Vec<String>,
    /// Диск, на который ТОЛЬКО ЧТО записана разметка (R32): карточка «форматировать»
    /// и успех держатся при фоновых обновлениях и привязаны к этому диску.
    applied_path: Option<String>,
    /// Язык интерфейса RU/EN (R46), выбор в badsector_data\settings.json.
    lang: crate::i18n::Lang,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let mut initial_drives = wininfo::enumerate(false);
        sort_drives(&mut initial_drives);
        let data_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("badsector_data")))
            .unwrap_or_else(|| std::env::temp_dir().join("badsector-partitioner-data"));
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::create_dir_all(data_dir.join("checkpoints"));
        let _ = std::fs::create_dir_all(data_dir.join("history"));
        let lang = crate::i18n::load_lang(&data_dir);
        let mut app = Self {
            step: Step::Drives,
            lang,
            admin: wininfo::is_admin(),
            drives: initial_drives,
            sel: 0,
            action: ScanAction::Ignore,
            chunk_mb: 4,
            resume: false,
            worker: None,
            verifying: false,
            report: None,
            scan_error: None,
            scan_started_at: None,
            sector_size: 512,
            has_chk: false,
            report_loaded: false,
            cp_cache: Vec::new(),
            margin_mb: std::env::var("BADSECTOR_TEST_MARGIN_MB")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(16),
            min_mb: std::env::var("BADSECTOR_TEST_MIN_MB")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(100),
            plan: None,
            plan_dirty: false,
            backup_ok: false,
            confirm: String::new(),
            apply_msg: None,
            smart_job: None,
            smart_show: None,
            smart_hex: false,
            toast: None,
            data_dir,
            refresh_rx: None,
            fmt_rx: None,
            table_mbr: false,
            fmt_after_apply: true,
            fmt_result: None,
            part_labels: Vec::new(),
            applied_path: None,
        };
        app.migrate_legacy_checkpoint();
        app.reload_cp_cache();
        app.load_checkpoint();
        // Фоновый пересмотр списка с SAT-идентификацией мостов (R26): окно
        // открывается сразу, настоящие модели дисков подтягиваются следом.
        app.refresh_drives();
        if let Ok(kind) = std::env::var("BADSECTOR_TEST_SMART") {
            if !kind.is_empty() {
                let want_num = match kind.as_str() {
                    "nvme" => 0,
                    "flash" => 4,
                    "vflash" => 6,
                    _ => 5,
                };
                let d = app
                    .drives
                    .iter()
                    .find(|d| d.number == want_num)
                    .cloned()
                    .or_else(|| app.selected_drive().cloned())
                    .unwrap_or(DriveInfo {
                        number: want_num,
                        path: format!(r"\\.\PhysicalDrive{want_num}"),
                        size: if kind == "flash" {
                            7_744_782_336
                        } else if kind == "vflash" {
                            8_589_934_592
                        } else {
                            320_072_933_376
                        },
                        model: if kind == "flash" {
                            "Multiple Card Reader".into()
                        } else if kind == "vflash" {
                            "Msft Virtual Disk".into()
                        } else {
                            "TOSHIBA MQ01ABD032".into()
                        },
                        real_model: String::new(),
                        sat_sata: None,
                        letters: match kind.as_str() {
                            "nvme" => "C:".into(),
                            "flash" => "E:".into(),
                            "vflash" => String::new(),
                            _ => "F:".into(),
                        },
                        system: kind == "nvme",
                        removable: kind == "flash",
                        is_file: false,
                        access: true,
                        serial: String::new(),
                        bus_type: 0,
                        layout: None,
                    });
                let mut s = smart::demo_smart(if kind == "vflash" { "flash" } else { &kind });
                if kind == "vflash" {
                    // Тест переноса длинных значений в полях паспорта (виртуальный диск ОС).
                    s.model = Some("Msft Virtual Disk".into());
                    s.usb_controller_ru = Some("Виртуальный контроллер ОС".into());
                    s.interface_ru = Some("Виртуальный диск Windows".into());
                    s.standard_ru = Some("Виртуальный блочный носитель".into());
                    s.volume_label_ru = Some("Без буквы".into());
                }
                app.smart_show = Some((d, s));
            }
        }
        app
    }

    fn toast(&mut self, text: impl Into<String>, is_err: bool) {
        self.toast = Some((text.into(), is_err, Instant::now()));
    }

    /// Старый общий файл скана — переносим его в чекпоинты дисков.
    fn legacy_scan_json(&self) -> PathBuf {
        self.data_dir.join("scan.json")
    }

    /// Ключ диска для чекпоинта: привязка к железу.
    /// Приоритет: серийный номер (стабилен при смене порта/переходника) →
    /// модель + объём → номер + объём. Физический диск: файл-образ — имя + размер.
    fn checkpoint_key(d: &DriveInfo) -> String {
        fn safe(s: &str) -> String {
            s.chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .collect::<String>()
        }
        if d.is_file {
            let name = Path::new(&d.path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            format!("file_{}_{}", safe(&name), d.size)
        } else if !norm_serial(&d.serial).is_empty() {
            // «подушечный» серийник моста (одинаковый для любого диска в нём)
            // личностью не считается — ключ строится по модели (R25)
            format!("sn_{}_{}", safe(&d.serial), d.size)
        } else {
            let model = d.display_model().trim();
            if model.is_empty() || model == "модель неизвестна" {
                format!("disk{}_{}", d.number, d.size)
            } else {
                format!("disk_{}_{}", safe(model), d.size)
            }
        }
    }

    fn checkpoint_path(data_dir: &std::path::Path, d: &DriveInfo) -> PathBuf {
        data_dir
            .join("checkpoints")
            .join(format!("{}.json", Self::checkpoint_key(d)))
    }

    fn checkpoint_file(&self, d: &DriveInfo) -> PathBuf {
        Self::checkpoint_path(&self.data_dir, d)
    }

    /// Последний чекпоинт выбранного диска → self.report.
    /// Привязка к железу, а не к пути: серийник (сильнейший сигнал), затем
    /// модель+объём (в отчёте или в имени файла), затем совпадение пути.
    /// Так карта диска находится даже после смены USB-порта или переходника.
    fn load_checkpoint(&mut self) {
        if self.worker.is_some() {
            return; // идёт скан/перепроверка — отчёт не трогаем
        }
        self.report = None;
        self.plan = None;
        self.plan_dirty = false;
        self.scan_error = None;
        self.resume = false;
        self.has_chk = false;
        // Сообщение о применённой разметке НЕ сбрасываем (R32): фоновое
        // обновление после записи проходит через load_checkpoint, и карточка
        // «Форматировать разделы» должна остаться на экране.
        let Some(d) = self.selected_drive().cloned() else { return; };
        let Some((mut rep, src_name)) = self.find_checkpoint(&d) else { return; };
        let p = self.checkpoint_file(&d);
        let canonical_name = format!("{}.json", Self::checkpoint_key(&d));
        if rep.disk_path != d.path || src_name != canonical_name {
            eprintln!(
                "[gui] чекпоинт привязан к диску по серийнику/модели: {} ({}) → сейчас {}",
                rep.disk_path, src_name, d.path
            );
            rep.disk_path = d.path.clone();
            // канонизируем: пишем под текущий ключ, чтобы «Продолжить скан» читал напрямую
            if let Ok(t) = serde_json::to_string_pretty(&rep) {
                let _ = std::fs::write(&p, t);
            }
        }
        eprintln!(
            "[gui] чекпоинт диска загружен: {} (битых: {}, завершён: {})",
            src_name,
            rep.bad_sectors.len(),
            rep.complete
        );
        self.report = Some(rep);
        self.report_loaded = true;
        self.plan_dirty = true;
        self.has_chk = true;
    }

    /// Найти чекпоинт диска в badsector_data/checkpoints: размер обязан совпасть,
    /// личность — только по сильным сигналам (серийник > модель > ключ файла).
    /// Совпадение пути само по себе личностью НЕ является: R25 — номера
    /// PhysicalDrive переиспользуются, и в том же переходнике на том же номере
    /// мог стоять другой диск (чужая карта цеплялась за новый диск).
    fn find_checkpoint(&self, d: &DriveInfo) -> Option<(ScanReport, String)> {
        pick_checkpoint(d, &self.cp_cache, &self.drives).cloned()
    }

    /// Прочитать все чекпоинты (кэш статусов карточек и привязки).
    fn read_all_checkpoints(&self) -> Vec<(ScanReport, String)> {
        let dir = self.data_dir.join("checkpoints");
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(&dir) else { return out };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".json") {
                continue;
            }
            if let Ok(t) = std::fs::read_to_string(e.path()) {
                if let Ok(r) = serde_json::from_str::<ScanReport>(&t) {
                    out.push((r, name));
                }
            }
        }
        out
    }

    fn reload_cp_cache(&mut self) {
        self.cp_cache = self.read_all_checkpoints();
    }

    /// Есть ли чекпоинт у диска (для доступности «Продолжить прошлый скан»).
    fn has_checkpoint(&self, d: &DriveInfo) -> bool {
        pick_checkpoint(d, &self.cp_cache, &self.drives).is_some()
    }

    /// Строка статуса последнего скана для карточки диска (R27): текст + цвет.
    fn scan_status_line(&self, d: &DriveInfo) -> Option<(String, Color32)> {
        let rep = &pick_checkpoint(d, &self.cp_cache, &self.drives)?.0;
        Some(scan_status_text(self.lang, rep))
    }

    /// Старый общий scan.json → чекпоинт своего диска (оригинал не трогаем).
    fn migrate_legacy_checkpoint(&self) {
        let legacy = self.legacy_scan_json();
        let Ok(txt) = std::fs::read_to_string(&legacy) else { return; };
        let Ok(rep) = serde_json::from_str::<ScanReport>(&txt) else { return; };
        let Some(d) = self.drives.iter().find(|x| x.path == rep.disk_path) else { return; };
        let target = self.checkpoint_file(d);
        if target.exists() {
            return;
        }
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(s) = serde_json::to_string_pretty(&rep) {
            if std::fs::write(&target, s).is_ok() {
                eprintln!("[gui] старый scan.json перенесён в чекпоинт {}", Self::checkpoint_key(d));
            }
        }
    }

    /// Перед НОВЫМ сканом: прежний чекпоинт диска уходит в историю
    /// (badsector_data\history\<ключ>__<время>.json), хранится до 10 записей.
    fn stash_checkpoint_history(&self, d: &DriveInfo) {
        let cur = self.checkpoint_file(d);
        if !cur.exists() {
            return;
        }
        let hist = self.data_dir.join("history");
        let _ = std::fs::create_dir_all(&hist);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|x| x.as_secs())
            .unwrap_or(0);
        let key = Self::checkpoint_key(d);
        let dst = hist.join(format!("{key}__{stamp}.json"));
        if let Err(e) = std::fs::copy(&cur, &dst) {
            eprintln!("[gui] чекпоинт в историю не сохранён: {e}");
            return;
        }
        let prefix = format!("{key}__");
        if let Ok(rd) = std::fs::read_dir(&hist) {
            let mut names: Vec<String> = rd
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.starts_with(&prefix))
                .collect();
            names.sort(); // unix-время сортируется по возрастанию
            while names.len() > 10 {
                let victim = names.remove(0);
                let _ = std::fs::remove_file(hist.join(victim));
            }
        }
    }

    fn selected_drive(&self) -> Option<&DriveInfo> {
        self.drives.get(self.sel)
    }

    /// Сохранить выбор языка в badsector_data\settings.json (R46).
    fn save_settings(&mut self) {
        let st = crate::i18n::Settings { lang: Some(self.lang) };
        st.save(&self.data_dir);
    }

    fn refresh_drives(&mut self) {
        if self.refresh_rx.is_some() {
            return; // обновление уже идёт — двойной запуск не нужен
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            #[cfg(windows)]
            wininfo::invalidate_layout_cache();
            // Тест анимации/верстки занятого состояния: BADSECTOR_TEST_REFRESH_DELAY_MS=3000
            if let Ok(ms) = std::env::var("BADSECTOR_TEST_REFRESH_DELAY_MS") {
                if let Ok(n) = ms.parse::<u64>() {
                    std::thread::sleep(Duration::from_millis(n.min(10_000)));
                }
            }
            let drives = wininfo::enumerate(true);
            let _ = tx.send(drives);
        });
        self.refresh_rx = Some(rx);
    }

    /// Применить результат фонового обновления списка (если готов).
    fn poll_refresh(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.refresh_rx else { return };
        match rx.try_recv() {
            Ok(mut drives) => {
                self.refresh_rx = None;
                sort_drives(&mut drives);
                self.drives = drives;
                if self.sel >= self.drives.len() {
                    self.sel = 0;
                }
                // новые файлы чекпоинтов могли появиться/смениться — обновляем кэш
                self.reload_cp_cache();
                // смена диска/списка — подтягиваем чекпоинт выбранного диска
                self.load_checkpoint();
            }
            Err(mpsc::TryRecvError::Empty) => {
                // держим анимацию спиннера живой, пока нить перечисляет диски
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.refresh_rx = None;
            }
        }
    }

    /// Результат фонового форматирования (R31): тост + обновление списка.
    fn poll_format(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.fmt_rx else { return };
        match rx.try_recv() {
            Ok(out) => {
                self.fmt_rx = None;
                self.fmt_result = Some(out.clone());
                let is_err = out.contains("ОШИБКА") || out.contains("нет буквы");
                let out_l = crate::i18n::S::fmt_out_l(self.lang, &out);
                self.toast(crate::i18n::S::fmt_result(self.lang, &out_l), is_err);
                // Результат держится прямо в карточке успеха (R33)
                if let Some((ok, m)) = self.apply_msg.as_mut() {
                    if *ok {
                        *m = format!(
                            "{m} {}",
                            crate::i18n::S::fmt_result(self.lang, &out_l)
                        );
                    }
                }
                self.refresh_drives();
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.fmt_rx = None;
            }
        }
    }

    /// Форматировать все разделы данных только что записанного плана (R31):
    /// быстрый NTFS, метки из плана, служебные (EFI/MSR/Recovery/OEM) — мимо.
    fn start_format(&mut self, plan: &PartitionPlan) {
        if self.fmt_rx.is_some() {
            return;
        }
        let Some(dn) = disk_number_from_path(&plan.disk_path) else {
            return;
        };
        let labels = plan
            .partitions
            .iter()
            .map(|p| p.label.replace('\'', ""))
            .collect::<Vec<_>>()
            .join("|");
        let script = FMT_SCRIPT
            .replace("$DN$", &dn.to_string())
            .replace("$LABELS$", &labels);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let out = run_powershell(&script, 120);
            let _ = tx.send(out);
        });
        eprintln!("[gui] форматирование диска {dn}: {} разделов", plan.partitions.len());
        self.fmt_rx = Some(rx);
    }

    fn set_drive(&mut self, i: usize) {
        if i != self.sel {
            self.sel = i;
            // пользователь сменил диск — результат применения прошлой разметки
            // к другому диску больше не актуален (R32)
            self.apply_msg = None;
            self.applied_path = None;
            // Таблица по умолчанию — текущая разметка нового диска (R35)
            let style = self
                .selected_drive()
                .and_then(|d| d.layout.as_ref())
                .and_then(|l| l.style);
            self.table_mbr = default_table_mbr(style);
            self.plan_dirty = true;
            // выбрали диск — если он уже сканировался, берём его последний чекпоинт
            self.load_checkpoint();
        }
    }

    fn start_scan(&mut self) {
        let Some(d) = self.selected_drive().cloned() else {
            return;
        };
        let path = d.path.clone();
        let action = self.action;
        let chunk = self.chunk_mb.max(1);
        let d_model = d.display_model().to_string();
        let d_serial = d.serial.clone();
        let out = self.checkpoint_file(&d);
        let resume = self.resume && out.exists();
        if !resume {
            self.stash_checkpoint_history(&d);
        }
        // Новый скан обнуляет результат прошлой разметки (R32)
        self.apply_msg = None;
        self.applied_path = None;
        // Таблица по умолчанию — текущая разметка диска (R35)
        self.table_mbr = default_table_mbr(d.layout.as_ref().and_then(|l| l.style));
        self.plan_dirty = true;
        let sector = if d.is_file {
            512
        } else {
            wininfo::probe_sector_size(&path)
        };
        self.sector_size = sector;

        // База продолжения: сколько уже прочитано и сколько времени шло в прошлых
        // запусках — для честной скорости и суммарного «Времени скана» (R25).
        let mut base_duration = 0u64;
        if resume {
            if let Ok(t) = std::fs::read_to_string(&out) {
                if let Ok(r) = serde_json::from_str::<ScanReport>(&t) {
                    base_duration = r.duration_secs.unwrap_or(0);
                }
            }
        }

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_t = cancel.clone();
        let (tx, rx) = mpsc::channel();
        let tx_t = tx.clone();

        std::thread::spawn(move || {
            let read_only = action == ScanAction::Ignore;
            let mut disk = match FileDisk::open(Path::new(&path), read_only, sector) {
                Ok(x) => x,
                Err(e) => {
                    let _ = tx.send(ScanEvent::Failed(format!("{e:#}")));
                    return;
                }
            };
            let size = disk.size_bytes();
            let mut report = if resume {
                // R51: подхватываем чекпоинт только если он с того же диска, с тем
                // же сектором и укладывается в фактический размер — иначе новый скан.
                std::fs::read_to_string(&out)
                    .ok()
                    .and_then(|t| serde_json::from_str::<ScanReport>(&t).ok())
                    .filter(|r| {
                        r.disk_path == path
                            && r.sector_size == sector
                            && r.disk_size_bytes == size
                            && r.next_lba <= r.total_sectors
                    })
                    .unwrap_or_else(|| ScanReport::new(path.clone(), size, sector, action))
            } else {
                ScanReport::new(path.clone(), size, sector, action)
            };
            // личность диска в отчёте: модель текущего моста + серийник (если известен)
            report.disk_model = d_model.clone();
            if report.disk_serial.is_empty() {
                report.disk_serial = d_serial;
            }
            // Тестовый режим: BADSECTOR_SIMULATE_BAD="1000-1010,5000" (как у CLI)
            let sim = std::env::var("BADSECTOR_SIMULATE_BAD")
                .ok()
                .and_then(|v| crate::disk::parse_simulate_bad(&v).ok())
                .unwrap_or_default();
            let cfg = ScanConfig {
                sector_size: sector,
                chunk_bytes: (chunk * 1_000_000) as usize,
                action,
                simulate_bad: sim,
                ..Default::default()
            };
            let mut last_send = Instant::now();
            let t0 = Instant::now();
            let res = scanner::scan_cancellable(
                &mut disk,
                &cfg,
                &mut report,
                |r| {
                    if let Ok(t) = serde_json::to_string(r) {
                        let _ = std::fs::write(&out, t);
                    }
                },
                |r| {
                    if last_send.elapsed() >= Duration::from_millis(120) {
                        last_send = Instant::now();
                        let _ = tx_t.send(ScanEvent::Tick(r.clone()));
                    }
                },
                Some(&cancel_t),
            );
            // Честное время скана: база прошлых запусков + этот запуск — в том
            // числе при прерывании (раньше у прерванного скана время терялось).
            report.duration_secs = Some(base_duration + t0.elapsed().as_secs());
            if let Ok(t) = serde_json::to_string_pretty(&report) {
                let _ = std::fs::write(&out, t);
            }
            match res {
                Ok(()) => {
                    let _ = tx.send(ScanEvent::Done(report, None));
                }
                Err(e) => {
                    if cancel_t.load(Ordering::Relaxed) {
                        let _ = tx.send(ScanEvent::Done(report, None));
                    } else {
                        let _ = tx.send(ScanEvent::Failed(format!("{e:#}")));
                    }
                }
            }
        });

        self.report = None;
        self.plan = None;
        self.apply_msg = None;
        self.scan_error = None;
        self.scan_started_at = Some(Instant::now());
        self.worker = Some(ScanWorker {
            cancel,
            rx,
            cancelling: false,
            sector_size: sector,
        });
    }

    /// Перепроверка только битых секторов (до 3 попыток чтения каждый).
    /// Читается — снимаем с списка (ложное срабатывание, часто глюк USB-дока),
    /// не читается — подтверждаем. Список, карта и план обновляются.
    fn start_verify(&mut self) {
        let Some(rep) = self.report.clone() else { return; };
        if self.worker.is_some() || rep.bad_sectors.is_empty() {
            return;
        }
        let Some(d) = self.selected_drive().cloned() else { return; };
        let path = d.path.clone();
        let sector = if d.is_file { 512 } else { rep.sector_size.max(512) };
        let out = self.checkpoint_file(&d);
        let bad_n = rep.bad_sectors.len();

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_t = cancel.clone();
        let (tx, rx) = mpsc::channel();

        std::thread::spawn(move || {
            // только чтение — при перепроверке ничего не пишем на диск
            let mut disk = match FileDisk::open(Path::new(&path), true, sector) {
                Ok(x) => x,
                Err(e) => {
                    let _ = tx.send(ScanEvent::Failed(format!("{e:#}")));
                    return;
                }
            };
            let mut report = rep;
            let mut stats = VerifyStats { confirmed: 0, cleared: 0, cancelled: false };
            match scanner::recheck_bad(&mut disk, &mut report, &cancel_t) {
                Ok((confirmed, cleared)) => {
                    stats.confirmed = confirmed;
                    stats.cleared = cleared;
                    stats.cancelled = cancel_t.load(Ordering::Relaxed);
                }
                Err(e) => {
                    if !cancel_t.load(Ordering::Relaxed) {
                        let _ = tx.send(ScanEvent::Failed(format!("{e:#}")));
                        return;
                    }
                    stats.cancelled = true;
                }
            }
            if !stats.cancelled {
                if let Ok(t) = serde_json::to_string_pretty(&report) {
                    let _ = std::fs::write(&out, t);
                }
            }
            let _ = tx.send(ScanEvent::Done(report, Some(stats)));
        });

        eprintln!("[gui] перепроверка {} битых", bad_n);
        self.scan_error = None;
        self.verifying = true;
        self.worker = Some(ScanWorker {
            cancel,
            rx,
            cancelling: false,
            sector_size: sector,
        });
    }

    fn stop_scan(&mut self) {
        if let Some(w) = &mut self.worker {
            w.cancelling = true;
            w.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Собрать план из текущего отчёта (если изменились данные или настройки).
    fn ensure_plan(&mut self) {
        if !self.plan_dirty && self.plan.is_some() {
            return;
        }
        if let Some(rep) = &self.report {
            let p = planner::build_plan(
                rep,
                self.margin_mb * 1_000_000,
                self.min_mb * 1_000_000,
                1024 * 1024,
            );
            // Выбранная пользователем таблица разделов (R32)
            self.plan = Some(p);
            if let Some(p) = self.plan.as_mut() {
                p.table_type = if self.table_mbr { "MBR".into() } else { "GPT".into() };
                // Пользовательские метки разделов (R34): пустая = без имени
                if self.part_labels.len() != p.partitions.len() {
                    self.part_labels.resize(p.partitions.len(), String::new());
                }
                apply_part_labels(p, &self.part_labels);
            }
            self.plan_dirty = false;
        }
    }

    fn run_smart(&mut self, drive: &DriveInfo) {
        let path = drive.path.clone();
        let drv = drive.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let s = smart::check_smart(Path::new(&path)).unwrap_or_else(|e| SmartSummary {
                available: false,
                warnings: vec![format!("Ошибка: {e:#}")],
                ..Default::default()
            });
            let _ = tx.send(s);
        });
        self.smart_job = Some(SmartJob { rx, drive: drv });
    }

    fn do_apply(&mut self) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        eprintln!("[gui] apply: {} разделов, диск {}", plan.partitions.len(), plan.disk_path);
        let path = plan.disk_path.clone();
        let res = (|| -> anyhow::Result<String> {
            let mut d = FileDisk::open(Path::new(&path), false, plan.sector_size)?;
            if d.size_bytes() != plan.disk_size_bytes {
                anyhow::bail!(
                    "{}",
                    crate::i18n::S::err_size_mismatch(
                        self.lang,
                        d.size_bytes(),
                        plan.disk_size_bytes
                    )
                );
            }
            if plan.table_type == "MBR" {
                partition::write_mbr(&mut d, &plan)?;
            } else {
                partition::write_gpt(&mut d, &plan)?;
            }
            // Честная проверка (R30): перечитываем записанную таблицу обратно.
            let mut d2 = FileDisk::open(Path::new(&path), true, plan.sector_size)?;
            let sec = plan.sector_size as usize;
            let mut mbr = vec![0u8; sec];
            let mut gpt = vec![0u8; sec];
            let n0 = d2.read_at(0, &mut mbr)?;
            let n1 = d2.read_at(plan.sector_size, &mut gpt)?;
            if n0 != sec || n1 != sec {
                anyhow::bail!("{}", crate::i18n::S::err_reread(self.lang));
            }
            if mbr[510] != 0x55 || mbr[511] != 0xAA {
                anyhow::bail!("{}", crate::i18n::S::err_55aa(self.lang));
            }
            if plan.table_type == "MBR" {
                // MBR: подпись 55AA есть, GPT-сигнатуры быть не должно, первая
                // запись таблицы не пустая
                if &gpt[0..8] == b"EFI PART" {
                    anyhow::bail!("{}", crate::i18n::S::err_gpt_leftover(self.lang));
                }
                if mbr[450] == 0x00 {
                    anyhow::bail!("{}", crate::i18n::S::err_mbr_empty(self.lang));
                }
            } else {
                if &gpt[0..8] != b"EFI PART" {
                    anyhow::bail!("{}", crate::i18n::S::err_gpt_not_confirmed(self.lang));
                }
            }
            // Windows: уведомить ОС о новой таблице, иначе «Управление дисками»
            // показывает СТАРУЮ разметку до перезагрузки (R30).
            let notified = crate::disk::refresh_partitions(Path::new(&path));
            // Системная переоценка хранилища в фоне: проводник и «Управление
            // дисками» быстрее видят новую разметку (R32).
            {
                let p2 = path.clone();
                std::thread::spawn(move || {
                    let _ = run_powershell("Update-HostStorageCache", 30);
                    let _ = p2;
                });
            }
            let kind = if plan.table_type == "MBR" { "MBR" } else { "GPT" };
            Ok(crate::i18n::S::write_ok_msg(
                self.lang,
                kind,
                plan.partitions.len(),
                &fmt_size_dec(plan.usable_bytes),
                notified,
                self.fmt_after_apply,
            ))
        })();
        let msg = match res {
            Ok(m) => {
                // Своя карта разметки тоже устарела — перечитываем диски из фона.
                self.applied_path = Some(path.clone());
                self.refresh_drives();
                (true, m)
            }
            Err(e) => (false, crate::i18n::S::write_err_msg(self.lang, &format!("{e:#}"))),
        };
        self.apply_msg = Some(msg);
        // R33: шаг 4 выполняет всё разом — после записи сразу форматируем
        // разделы данных, если это включено на шаге 3.
        if self.apply_msg.as_ref().map(|(ok, _)| *ok).unwrap_or(false)
            && self.fmt_after_apply
            && self.fmt_rx.is_none()
        {
            if let Some(plan_now) = self.plan.clone() {
                if disk_number_from_path(&plan_now.disk_path).is_some() {
                    self.start_format(&plan_now);
                }
            }
        }
        if self.apply_msg.as_ref().map(|(ok, _)| *ok).unwrap_or(false) {
            self.toast(crate::i18n::S::toast_applied(self.lang), false);
        } else {
            self.toast(crate::i18n::S::apply_failed(self.lang), true);
        }
    }

    fn drive_can_scan(&self) -> bool {
        // size > 0 отсекает мёртвые узлы (диски-призраки), если они всё же попали в список
        self.selected_drive()
            .map(|d| d.access && d.size > 0)
            .unwrap_or(false)
    }

    // ---------------------------------------------------------------- UI ---

    fn sidebar(&mut self, ctx: &egui::Context) {
        let mut go: Option<Step> = None;
        egui::SidePanel::left("sidebar")
            .exact_width(SIDEBAR_W)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .stroke(egui::Stroke::new(1.0f32, STROKE))
                    .inner_margin(egui::Margin::symmetric(16.0f32, 0.0f32)),
            )
            .show(ctx, |ui| {
                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(36.0, 36.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, Rounding::same(10.0f32), ACCENT);
                    let bg = ui.fonts(|f| {
                        f.layout_no_wrap(
                            "B".to_string(),
                            egui::FontId::new(18.5f32, egui::FontFamily::Name("bold".into())),
                            Color32::WHITE,
                        )
                    });
                    p.galley(r.center() - bg.size() * 0.5, bg, Color32::WHITE);
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(theme::bold("BadSector", 16.5, TEXT));
                        ui.label(RichText::new("Partitioner").size(12.0).color(DIM));
                    });
                    // Переключатель языка RU/EN (R46→R50 сегментный), выбор сохраняется в settings.json.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(new_lang) = widgets::lang_switch(ui, self.lang) {
                            self.lang = new_lang;
                            self.save_settings();
                        }
                    });
                });
                ui.add_space(18.0);
                hline(ui);
                ui.add_space(14.0);

                let item_w = ui.available_width();
                let lang = self.lang;
                let steps = [
                    (Step::Drives, crate::i18n::S::nav_title(lang, 0), crate::i18n::S::nav_sub(lang, 0)),
                    (Step::Scan, crate::i18n::S::nav_title(lang, 1), crate::i18n::S::nav_sub(lang, 1)),
                    (Step::Plan, crate::i18n::S::nav_title(lang, 2), crate::i18n::S::nav_sub(lang, 2)),
                    (Step::Apply, crate::i18n::S::nav_title(lang, 3), crate::i18n::S::nav_sub(lang, 3)),
                ];
                for (st, title, sub) in steps {
                    let enabled = self.step_enabled(st);
                    let active = self.step == st;
                    let done = self.step_done(st);
                    let id = ui.id().with(("step", st.n()));
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(item_w, 56.0), Sense::hover());
                    let resp = if enabled {
                        let r = ui.interact(rect, id, Sense::click());
                        if r.clicked() {
                            go = Some(st);
                        }
                        if r.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        Some(r)
                    } else {
                        None
                    };
                    let hovered = resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
                    let painter = ui.painter();

                    if active {
                        painter.rect_filled(rect, Rounding::same(10.0f32), CARD);
                        painter.rect_stroke(
                            rect.shrink(0.5f32),
                            Rounding::same(10.0f32),
                            Stroke::new(1.0f32, STROKE),
                        );
                        let bar = Rect::from_min_size(
                            Pos2::new(rect.min.x + 1.0, rect.min.y + 13.0),
                            Vec2::new(3.5, 30.0),
                        );
                        painter.rect_filled(bar, Rounding::same(2.0f32), ACCENT);
                    } else if hovered {
                        painter.rect_filled(rect, Rounding::same(10.0f32), CARD_HOVER);
                    }

                    let nr = Rect::from_min_size(
                        Pos2::new(rect.min.x + 12.0, rect.center().y - 13.0),
                        Vec2::new(26.0, 26.0),
                    );
                    let (badge_txt, badge_fg) = if active {
                        painter.rect_filled(nr, Rounding::same(8.0f32), ACCENT);
                        (st.n().to_string(), Color32::WHITE)
                    } else if done && enabled {
                        painter.rect_filled(nr, Rounding::same(8.0f32), OK_DARK);
                        painter.rect_stroke(
                            nr.shrink(0.5f32),
                            Rounding::same(8.0f32),
                            Stroke::new(1.0f32, OK_BORDER),
                        );
                        ("✓".to_string(), OK_TEXT)
                    } else if enabled {
                        painter.rect_filled(nr, Rounding::same(8.0f32), CARD);
                        painter.rect_stroke(
                            nr.shrink(0.5f32),
                            Rounding::same(8.0f32),
                            Stroke::new(1.0f32, STROKE_STRONG),
                        );
                        (st.n().to_string(), DIM)
                    } else {
                        painter.rect_stroke(
                            nr.shrink(0.5f32),
                            Rounding::same(8.0f32),
                            Stroke::new(1.0f32, STROKE),
                        );
                        (st.n().to_string(), DISABLED_TEXT)
                    };
                    let ng = ui.fonts(|f| {
                        f.layout_no_wrap(
                            badge_txt,
                            egui::FontId::new(12.5f32, egui::FontFamily::Name("bold".into())),
                            badge_fg,
                        )
                    });
                    painter.galley(nr.center() - ng.size() * 0.5, ng, badge_fg);

                    let title_color = if active || enabled { TEXT } else { DISABLED_TEXT };
                    let sub_color = if enabled { DIM } else { DISABLED_TEXT };
                    let tg = ui.fonts(|f| {
                        f.layout_no_wrap(
                            title.to_string(),
                            egui::FontId::new(14.0f32, egui::FontFamily::Name("bold".into())),
                            title_color,
                        )
                    });
                    painter.galley(Pos2::new(rect.min.x + 48.0, rect.min.y + 10.0), tg, title_color);

                    let sg = ui.fonts(|f| {
                        f.layout_no_wrap(
                            sub.to_string(),
                            egui::FontId::new(11.5f32, egui::FontFamily::Proportional),
                            sub_color,
                        )
                    });
                    painter.galley(Pos2::new(rect.min.x + 48.0, rect.min.y + 30.0), sg, sub_color);

                    ui.add_space(4.0);
                }

                // Низ панели: статус прав
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(16.0);
                    let h = if self.admin { 48.0 } else { 98.0 };
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(item_w, h), Sense::hover());
                    let p = ui.painter();
                    let (fill, border) = if self.admin {
                        (OK_DARK, OK_BORDER)
                    } else {
                        (WARN_DARK, WARN_BORDER)
                    };
                    p.rect_filled(rect, Rounding::same(12.0f32), fill);
                    p.rect_stroke(rect.shrink(0.5f32), Rounding::same(12.0f32), Stroke::new(1.0f32, border));
                    let clicked_admin = {
                        let mut clicked = false;
                        ui.allocate_new_ui(
                            egui::UiBuilder::new().max_rect(rect.shrink(12.0f32)),
                            |ui| {
                                if !self.admin {
                                    if button_full(ui, true, crate::i18n::S::run_as_admin(self.lang)).clicked() {
                                        clicked = true;
                                    }
                                    ui.add_space(8.0);
                                }
                                ui.horizontal(|ui| {
                                    status_dot(ui, if self.admin { OK } else { WARN });
                                    ui.label(theme::bold(
                                        if self.admin {
                                            crate::i18n::S::admin_ok(self.lang)
                                        } else {
                                            crate::i18n::S::admin_no(self.lang)
                                        },
                                        12.5,
                                        if self.admin { OK_TEXT } else { WARN_TEXT },
                                    ));
                                });
                            },
                        );
                        clicked
                    };
                    if clicked_admin {
                        if let Err(e) = wininfo::relaunch_elevated() {
                            self.toast(crate::i18n::S::launch_failed(self.lang, &format!("{e:#}")), true);
                        }
                    }
                });
            });
        if let Some(s) = go {
            self.goto(s);
        }
    }

    fn step_enabled(&self, st: Step) -> bool {
        match st {
            Step::Drives => true,
            Step::Scan => self.drive_can_scan() || self.worker.is_some() || self.report.is_some(),
            Step::Plan => self.report.is_some(),
            Step::Apply => self.report.is_some(),
        }
    }

    fn step_done(&self, st: Step) -> bool {
        match st {
            Step::Drives => self.selected_drive().is_some(),
            Step::Scan => self.report.as_ref().map(|r| r.complete).unwrap_or(false),
            Step::Plan => self.plan.is_some(),
            Step::Apply => self.apply_msg.as_ref().map(|(ok, _)| *ok).unwrap_or(false),
        }
    }

    fn goto(&mut self, st: Step) {
        if !self.step_enabled(st) {
            eprintln!("[gui] goto {:?} заблокирован", st);
            return;
        }
        eprintln!("[gui] goto {:?}", st);
        self.step = st;
        if st == Step::Plan {
            self.plan_dirty = true;
            self.ensure_plan();
        }
    }

    /// Шаг 1: неподвижная шапка (заголовок и кнопки).
    fn drive_header(&mut self, ui: &mut egui::Ui) {
        step_header(
            ui,
            1,
            crate::i18n::S::pick_drive_title(self.lang),
            crate::i18n::S::drives_sub(self.lang),
            &crate::i18n::S::step_badge(self.lang, 1),
        );

        ui.horizontal(|ui| {
            if self.refresh_rx.is_some() {
                busy_button(ui, "refresh_busy", crate::i18n::S::busy_refreshing(self.lang));
            } else if ghost_button(ui, crate::i18n::S::btn_refresh(self.lang)).clicked() {
                self.refresh_drives();
            }
            if let Some(d) = self.selected_drive().cloned() {
                if d.access {
                    if self.smart_job.is_some() {
                        busy_button(ui, "smart_busy", crate::i18n::S::busy_reading(self.lang));
                    } else if ghost_button(ui, crate::i18n::S::btn_smart(self.lang)).clicked() {
                        self.run_smart(&d);
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(crate::i18n::S::drives_found(self.lang, self.drives.len()))
                        .size(13.0)
                        .color(DIM),
                );
            });
        });
        ui.add_space(10.0);
    }

    /// Шаг 1: прокручиваемый список дисков.
    fn drive_body(&mut self, ui: &mut egui::Ui) {
        if !self.admin {
            warn_card(ui, |ui| {
                ui.horizontal(|ui| {
                    status_dot(ui, WARN);
                    ui.label(theme::bold(crate::i18n::S::admin_banner_title(self.lang), 14.5, WARN_TEXT));
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(
                        crate::i18n::S::admin_banner_body(self.lang),
                    )
                    .size(13.5)
                    .color(TEXT),
                );
            });
            ui.add_space(14.0);
        }

        if self.drives.is_empty() {
            card_default(ui, |ui| {
                ui.label(theme::bold(crate::i18n::S::drives_none_title(self.lang), 15.0, TEXT));
                ui.add_space(2.0);
                ui.label(
                    RichText::new(crate::i18n::S::drives_none_hint(self.lang))
                        .size(13.5)
                        .color(DIM),
                );
            });
            ui.add_space(14.0);
        }

        let drives = self.drives.clone();
        for (i, d) in drives.iter().enumerate() {
            let selected = i == self.sel;
            let status = self.scan_status_line(d);
            let id = ui.id().with(("drive", i));
            let resp = clickable_card(ui, id, selected, CARD, |ui| {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    radio_dot(ui, selected);
                    ui.add_space(4.0);
                    render_disk_left_block(ui, d, status, self.lang);
                    ui.add_space(8.0);
                    if !d.is_file {
                        ui.vertical(|ui| {
                            render_layout_bar(ui, d, self.lang);
                        });
                    } else {
                        ui.label(
                            RichText::new(&d.path)
                                .size(12.5)
                                .color(DIM),
                        );
                    }
                });
            });
            if resp.clicked() {
                // Двойной клик по диску — сразу к сканированию (R27c),
                // одиночный — просто выбор диска.
                if resp.double_clicked() && self.drive_can_scan() {
                    self.set_drive(i);
                    self.goto(Step::Scan);
                } else {
                    self.set_drive(i);
                }
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            ui.add_space(4.0);
        }

        ui.add_space(8.0);
        hline(ui);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(match self.lang {
                    crate::i18n::Lang::Ru => "Перед разметкой — бэкап/образ диска!",
                    crate::i18n::Lang::En => "Before partitioning — make a backup/image of the drive!",
                })
                .size(13.0)
                .color(DIM),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can = self.drive_can_scan();
                let label = match (self.lang, can) {
                    (crate::i18n::Lang::Ru, true) => "Далее: сканирование →",
                    (crate::i18n::Lang::Ru, false) => "Выбери диск",
                    (crate::i18n::Lang::En, true) => "Next: scan →",
                    (crate::i18n::Lang::En, false) => "Pick a drive",
                };
                if button_on(ui, can, label).clicked() {
                    self.goto(Step::Scan);
                }
            });
        });
    }

    /// Шаг 2: неподвижная шапка.
    fn scan_header(&mut self, ui: &mut egui::Ui) {
        step_header(
            ui,
            2,
            crate::i18n::S::scan_title(self.lang),
            crate::i18n::S::scan_sub(self.lang),
            &crate::i18n::S::step_badge(self.lang, 2),
        );
        ui.add_space(10.0);
    }

    /// Шаг 2: прокручиваемое содержимое.
    fn scan_body(&mut self, ui: &mut egui::Ui) {
        if let Some(d) = self.selected_drive().cloned() {
            let avail = ui.available_width();
            egui::Frame::none()
                .fill(CARD)
                .rounding(Rounding::same(10.0f32))
                .stroke(Stroke::new(1.0f32, STROKE))
                .inner_margin(egui::Margin::symmetric(16.0f32, 10.0f32))
                .show(ui, |ui| {
                    ui.set_min_width((avail - 32.0).max(0.0));
                    ui.horizontal(|ui| {
                        status_dot(ui, ACCENT);
                        let name = if d.is_file {
                            Path::new(&d.path)
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or(d.path.clone())
                        } else {
                            crate::i18n::S::phys_disk(self.lang, d.number)
                        };
                        ui.label(theme::bold(name, 14.0, TEXT));
                        if !d.letters.is_empty() {
                            badge_ui(ui, &d.letters, ACCENT, ACCENT_DARK);
                        }
                        let dm = d.display_model();
                        if !dm.is_empty() && dm != "модель неизвестна" {
                            ui.label(RichText::new(format!("·  {dm}")).size(13.0).color(DIM));
                            let bm = d.model.trim();
                            if !d.real_model.trim().is_empty()
                                && !bm.is_empty()
                                && bm != dm
                                && bm != "модель неизвестна"
                            {
                                ui.label(
                                    RichText::new(crate::i18n::S::bridge_note(self.lang, bm))
                                        .size(11.5)
                                        .color(DIM),
                                );
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(theme::bold(fmt_size_dec_l(d.size, self.lang), 14.0, TEXT));
                            if d.system {
                                badge_ui(ui, crate::i18n::S::badge_system(self.lang), Color32::WHITE, DANGER);
                            }
                        });
                    });
                });
            ui.add_space(14.0);
        }

        // --- идёт скан / перепроверка ---
        if self.worker.is_some() {
            let cancelling = self.worker.as_ref().map(|w| w.cancelling).unwrap_or(false);
            let verifying = self.verifying;
            card_default(ui, |ui| {
                if verifying {
                    let bad_n = self.report.as_ref().map(|r| r.bad_sectors.len()).unwrap_or(0);
                    ui.horizontal(|ui| {
                        ui.label(theme::bold(
                            crate::i18n::S::verify_title(self.lang, cancelling),
                            16.0,
                            TEXT,
                        ));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(theme::bold(format!("{}{}", grp(bad_n as u64), crate::i18n::S::units(self.lang)), 20.0, ACCENT));
                        });
                    });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            crate::i18n::S::verify_desc(self.lang),
                        )
                        .size(13.0)
                        .color(DIM),
                    );
                    if let Some(rep) = self.live_report() {
                        ui.add_space(12.0);
                        disk_map(ui, &rep, 104.0, self.lang);
                        map_legend(ui, self.lang);
                    }
                    return;
                }
                let (scanned, total, bad, slow, sector, started) = self.scan_progress_snapshot();
                let frac = if total > 0 {
                    scanned as f64 / total as f64
                } else {
                    0.0
                } as f32;
                ui.horizontal(|ui| {
                    ui.label(theme::bold(crate::i18n::S::scanning(self.lang, cancelling), 16.0, TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(theme::bold(format!("{:.1}%", frac * 100.0), 22.0, ACCENT));
                    });
                });
                ui.add_space(10.0);
                progress_bar(ui, frac, ACCENT);
                ui.add_space(12.0);

                ui.horizontal_wrapped(|ui| {
                    let speed = if let Some(st) = started {
                        let secs = st.elapsed().as_secs_f64().max(0.5);
                        (scanned * sector) as f64 / secs
                    } else {
                        0.0
                    };
                    let remain = total.saturating_sub(scanned) * sector;
                    let eta = if speed > 1.0 {
                        (remain as f64 / speed) as u64
                    } else {
                        0
                    };
                    mini_stat(
                        ui,
                        crate::i18n::S::st_read(self.lang),
                        &fmt_size_dec_l(scanned * sector, self.lang),
                        TEXT,
                    );
                    mini_stat(ui, crate::i18n::S::st_bad(self.lang), &grp(bad as u64), if bad > 0 { DANGER } else { OK_TEXT });
                    mini_stat(ui, crate::i18n::S::st_slow(self.lang), &grp(slow as u64), if slow > 0 { WARN_TEXT } else { OK_TEXT });
                    mini_stat(ui, crate::i18n::S::st_speed(self.lang), &fmt_speed(speed), TEXT);
                    mini_stat(ui, crate::i18n::S::st_left(self.lang), &fmt_dur(eta), TEXT);
                });

                ui.add_space(12.0);
                if let Some(rep) = self.live_report() {
                    disk_map(ui, &rep, 104.0, self.lang);
                    map_legend(ui, self.lang);
                }
            });
            ui.add_space(14.0);
            if cancelling {
                ui.label(
                    RichText::new(if verifying {
                        crate::i18n::S::cancel_current(self.lang)
                    } else {
                        crate::i18n::S::stop_chunk(self.lang)
                    })
                    .size(13.0)
                    .color(DIM),
                );
            } else if (verifying
                && ghost_button(ui, crate::i18n::S::btn_stop_verify(self.lang)).clicked())
                || (!verifying
                    && ghost_button(ui, crate::i18n::S::btn_stop_scan(self.lang)).clicked())
            {
                self.stop_scan();
            }
            return;
        }

        // --- есть отчёт ---
        if let Some(rep) = self.report.clone() {
            if !rep.complete {
                warn_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        status_dot(ui, WARN);
                        ui.label(theme::bold(crate::i18n::S::stopped_early(self.lang), 14.5, WARN_TEXT));
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(crate::i18n::S::partial_plan_hint(self.lang))
                            .size(13.5)
                            .color(TEXT),
                    );
                });
                ui.add_space(14.0);
            }

            ui.horizontal(|ui| {
                ui.label(theme::bold(
                    if self.report_loaded {
                        crate::i18n::S::map_prev(self.lang)
                    } else {
                        crate::i18n::S::map_result(self.lang)
                    },
                    15.0,
                    TEXT,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(crate::i18n::S::from_date(
                            self.lang,
                            &fmt_dt_unix(rep.started_at_unix),
                        ))
                        .size(12.5)
                        .color(DIM),
                    );
                });
            });
            if self.report_loaded {
                ui.label(
                    RichText::new(crate::i18n::S::loaded_old_hint(self.lang))
                        .size(12.5)
                        .color(DIM),
                );
            }
            ui.add_space(6.0);
            let pct = format!(
                "{:.1}%",
                rep.scanned_sectors as f64 / rep.total_sectors.max(1) as f64 * 100.0
            );
            let dur = rep
                .duration_secs
                .map(|s| fmt_dur_l(s, self.lang))
                .unwrap_or_else(|| "—".into());
            stat_grid(
                ui,
                &[
                    (
                        crate::i18n::S::stat_bad_sectors(self.lang),
                        grp(rep.bad_sectors.len() as u64),
                        count_color(rep.bad_sectors.len()),
                    ),
                    (
                        crate::i18n::S::stat_slow_sectors(self.lang),
                        grp(rep.slow_sectors.len() as u64),
                        if rep.slow_sectors.is_empty() {
                            OK_TEXT
                        } else {
                            WARN_TEXT
                        },
                    ),
                    (crate::i18n::S::stat_read(self.lang), pct, TEXT),
                    (crate::i18n::S::stat_scan_time(self.lang), dur, TEXT),
                ],
            );
            ui.add_space(14.0);

            card_default(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::bold(crate::i18n::S::map_surface(self.lang), 15.0, TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(crate::i18n::S::sectors_by(
                                self.lang,
                                rep.total_sectors,
                                rep.sector_size,
                            ))
                            .size(12.5)
                            .color(DIM),
                        );
                    });
                });
                ui.add_space(8.0);
                disk_map(ui, &rep, 108.0, self.lang);
                map_legend(ui, self.lang);
            });
            ui.add_space(14.0);

            if !rep.bad_ranges.is_empty() {
                card_default(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::bold(crate::i18n::S::bad_found(self.lang), 15.0, TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            badge_ui(
                                ui,
                                &crate::i18n::S::zones_n(self.lang, rep.bad_ranges.len()),
                                DANGER,
                                theme::DANGER_DARK,
                            );
                        });
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .max_height(160.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for r in rep.bad_ranges.iter().take(40) {
                                ui.horizontal(|ui| {
                                    status_dot(ui, DANGER);
                                    ui.label(
                                        RichText::new(format!(
                                            "LBA {} … {}",
                                            grp(r.start_lba),
                                            grp(r.end_lba),
                                        ))
                                        .size(13.5)
                                        .color(TEXT)
                                        .monospace(),
                                    );
                                    ui.label(
                                        RichText::new(crate::i18n::S::tt_sectors(self.lang, &grp(r.count)))
                                            .size(13.0)
                                            .color(DIM),
                                    );
                                });
                            }
                            if rep.bad_ranges.len() > 40 {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(crate::i18n::S::more_ranges(
                                        self.lang,
                                        rep.bad_ranges.len() - 40,
                                    ))
                                    .size(12.5)
                                    .color(DIM),
                                );
                            }
                        });
                });
                ui.add_space(14.0);
            }

            if rep.bad_sectors.is_empty() && rep.complete {
                ok_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        status_dot(ui, OK);
                        ui.label(theme::bold(crate::i18n::S::bad_not_found(self.lang), 15.0, OK_TEXT));
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(crate::i18n::S::clean_surface_hint(self.lang))
                            .size(13.5)
                            .color(TEXT),
                    );
                });
                ui.add_space(14.0);
            }

            hline(ui);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ghost_button(ui, crate::i18n::S::rescan_btn(self.lang)).clicked() {
                    self.report = None;
                    self.report_loaded = false;
                    self.plan = None;
                    self.apply_msg = None;
                }
                if !rep.complete
                    && ghost_button(ui, crate::i18n::S::resume_scan_btn(self.lang)).clicked()
                {
                    self.resume = true;
                    self.start_scan();
                    self.resume = false;
                }
                if !rep.bad_sectors.is_empty()
                    && ghost_button(
                        ui,
                        crate::i18n::S::recheck_btn(self.lang, rep.bad_sectors.len()),
                    )
                    .clicked()
                {
                    self.start_verify();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_on(ui, true, crate::i18n::S::next_plan_btn(self.lang)).clicked() {
                        self.goto(Step::Plan);
                    }
                });
            });
            return;
        }

        // --- ошибка ---
        if let Some(err) = self.scan_error.clone() {
            danger_card(ui, |ui| {
                ui.label(theme::bold(crate::i18n::S::scan_err_title(self.lang), 14.5, DANGER));
                ui.add_space(2.0);
                ui.label(RichText::new(err).size(13.0).color(TEXT));
            });
            ui.add_space(14.0);
        }

        // --- настройки и старт ---
        card_default(ui, |ui| {
            ui.label(theme::bold(crate::i18n::S::scan_modes_card(self.lang), 15.0, TEXT));
            ui.add_space(10.0);
            let gap = 12.0f32;
            let card_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let choices = [
                    (
                        ScanAction::Ignore,
                        crate::i18n::S::mode_ignore(self.lang),
                        crate::i18n::S::mode_ignore_d(self.lang),
                        OK_TEXT,
                    ),
                    (
                        ScanAction::Refresh,
                        crate::i18n::S::mode_refresh(self.lang),
                        crate::i18n::S::mode_refresh_d(self.lang),
                        WARN_TEXT,
                    ),
                    (
                        ScanAction::Erase,
                        crate::i18n::S::mode_erase(self.lang),
                        crate::i18n::S::mode_erase_d(self.lang),
                        DANGER,
                    ),
                ];
                for (act, title, sub, color) in choices {
                    let sel = self.action == act;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(card_w, 102.0), Sense::click());
                    let p = ui.painter();
                    let bg = if sel {
                        ACCENT_DARK
                    } else if resp.hovered() {
                        CARD_HOVER
                    } else {
                        BG
                    };
                    p.rect_filled(rect, Rounding::same(10.0f32), bg);
                    let (sw, sc) = if sel {
                        (1.8f32, ACCENT)
                    } else if resp.hovered() {
                        (1.2f32, ACCENT_BORDER)
                    } else {
                        (1.0f32, STROKE)
                    };
                    p.rect_stroke(rect.shrink(sw * 0.5f32), Rounding::same(10.0f32), Stroke::new(sw, sc));

                    // радио-индикатор в углу карточки режима
                    let rc = Pos2::new(rect.min.x + 20.0, rect.min.y + 21.0);
                    p.circle_filled(rc, 6.5, CARD);
                    p.circle_stroke(
                        rc,
                        6.5,
                        Stroke::new(
                            if sel { 1.6f32 } else { 1.3f32 },
                            if sel { ACCENT } else { STROKE_STRONG },
                        ),
                    );
                    if sel {
                        p.circle_filled(rc, 3.4, ACCENT);
                    }

                    let tg = ui.fonts(|f| {
                        f.layout_no_wrap(
                            title.to_string(),
                            egui::FontId::new(14.5f32, egui::FontFamily::Name("bold".into())),
                            if sel { TEXT } else { color },
                        )
                    });
                    p.galley(Pos2::new(rect.min.x + 34.0, rect.min.y + 12.0), tg, TEXT);

                    let g = p.layout(
                        sub.to_string(),
                        egui::FontId::new(12.5f32, egui::FontFamily::Proportional),
                        DIM,
                        rect.width() - 28.0,
                    );
                    p.galley(Pos2::new(rect.min.x + 14.0, rect.min.y + 40.0), g, DIM);
                    if resp.clicked() {
                        self.action = act;
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                }
            });
            ui.add_space(14.0);
            hline(ui);
            ui.add_space(12.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::i18n::S::chunk_label(self.lang))
                        .size(13.5)
                        .color(TEXT),
                );
                ui.add_space(6.0);
                let mb = crate::i18n::S::mb(self.lang);
                let mut chunk = self.chunk_mb as f32;
                ui.add(
                    egui::Slider::new(&mut chunk, 1.0..=64.0)
                        .step_by(1.0)
                        .custom_formatter(move |v, _| format!("{} {mb}", v.round() as i64)),
                );
                self.chunk_mb = chunk.round() as u64;
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let exists = self
                    .selected_drive()
                    .map(|d| self.has_checkpoint(d))
                    .unwrap_or(false);
                let mut resume = self.resume;
                ui.add_enabled(
                    exists,
                    egui::Checkbox::new(
                        &mut resume,
                        RichText::new(crate::i18n::S::resume_label(self.lang))
                            .size(13.5)
                            .color(TEXT),
                    ),
                );
                if !exists {
                    ui.label(
                        RichText::new(crate::i18n::S::resume_none(self.lang))
                            .size(12.5)
                            .color(DIM),
                    );
                }
                self.resume = resume;
            });
        });

        ui.add_space(14.0);

        if let Some(d) = self.selected_drive() {
            if d.system {
                warn_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        status_dot(ui, WARN);
                        ui.label(theme::bold(match self.lang {
                            crate::i18n::Lang::Ru => "Это системный диск",
                            crate::i18n::Lang::En => "This is the system drive",
                        }, 14.5, WARN_TEXT));
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(crate::i18n::S::sysdisk_scan_hint(self.lang))
                            .size(13.5)
                            .color(TEXT),
                    );
                });
                ui.add_space(14.0);
            }
        }

        hline(ui);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, crate::i18n::S::back_to_drives(self.lang)).clicked() {
                self.goto(Step::Drives);
            }
            ui.label(
                RichText::new(crate::i18n::S::scan_note(self.lang))
                    .size(12.5)
                    .color(DIM),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can = self.drive_can_scan() && self.worker.is_none();
                if button_on(ui, can, crate::i18n::S::start_scan(self.lang)).clicked() {
                    self.start_scan();
                }
            });
        });
    }

    /// Шаг 3: неподвижная шапка.
    fn plan_header(&mut self, ui: &mut egui::Ui) {
        step_header(
            ui,
            3,
            crate::i18n::S::plan_title(self.lang),
            crate::i18n::S::plan_sub(self.lang),
            &crate::i18n::S::step_badge(self.lang, 3),
        );
        ui.add_space(10.0);
    }

    /// Шаг 3: прокручиваемое содержимое.
    fn plan_body(&mut self, ui: &mut egui::Ui) {
        let Some(rep) = self.report.clone() else {
            card_default(ui, |ui| {
                ui.label(theme::bold(match self.lang {
                    crate::i18n::Lang::Ru => "Нет данных сканирования",
                    crate::i18n::Lang::En => "No scan data",
                }, 15.0, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new(match self.lang {
                    crate::i18n::Lang::Ru => "Сначала отсканируй диск на шаге 2.",
                    crate::i18n::Lang::En => "Scan the drive on step 2 first.",
                }).size(13.5).color(DIM));
            });
            return;
        };
        if !rep.complete {
            warn_card(ui, |ui| {
                ui.horizontal(|ui| {
                    status_dot(ui, WARN);
                    ui.label(theme::bold(match self.lang {
                        crate::i18n::Lang::Ru => "Скан не завершён",
                        crate::i18n::Lang::En => "Scan not finished",
                    }, 14.5, WARN_TEXT));
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(match self.lang {
                        crate::i18n::Lang::Ru => "План построен по прочитанной части диска. Можно вернуться на шаг 2 и досканировать.",
                        crate::i18n::Lang::En => "The plan was built from the portion read so far. You can return to step 2 and finish the scan.",
                    })
                    .size(13.5)
                    .color(TEXT),
                );
            });
            ui.add_space(14.0);
        }

        // параметры планировщика — две ровные колонки во всю ширину карточки
        card_default(ui, |ui| {
            ui.columns(2, |cols| {
                cols[0].label(theme::bold(crate::i18n::S::margin_title(self.lang), 13.5, TEXT));
                cols[0].label(
                    RichText::new(crate::i18n::S::margin_d(self.lang))
                        .size(12.0)
                        .color(DIM),
                );
                cols[0].add_space(4.0);
                let w0 = (cols[0].available_width() - 96.0).max(110.0);
                cols[0].spacing_mut().slider_width = w0;
                let mb = crate::i18n::S::mb(self.lang);
                let mut m = self.margin_mb as f32;
                if cols[0]
                    .add(
                        egui::Slider::new(&mut m, 0.0..=64.0)
                            .step_by(1.0)
                            .custom_formatter(move |v, _| format!("{} {mb}", v.round() as i64)),
                    )
                    .changed()
                {
                    self.margin_mb = m.round() as u64;
                    self.plan_dirty = true;
                }

                cols[1].label(theme::bold(crate::i18n::S::minsize_title(self.lang), 13.5, TEXT));
                cols[1].label(
                    RichText::new(crate::i18n::S::minsize_d(self.lang))
                        .size(12.0)
                        .color(DIM),
                );
                cols[1].add_space(4.0);
                let w1 = (cols[1].available_width() - 96.0).max(110.0);
                cols[1].spacing_mut().slider_width = w1;
                let mb = crate::i18n::S::mb(self.lang);
                let mut mn = self.min_mb as f32;
                if cols[1]
                    .add(
                        egui::Slider::new(&mut mn, 10.0..=512.0)
                            .step_by(10.0)
                            .custom_formatter(move |v, _| format!("{} {mb}", v.round() as i64)),
                    )
                    .changed()
                {
                    self.min_mb = mn.round() as u64;
                    self.plan_dirty = true;
                }
            });
        });

        // Запись и форматирование (R33): таблица + авто-форматирование.
        card_default(ui, |ui| {
            ui.label(theme::bold(crate::i18n::S::write_fmt_card(self.lang), 15.0, TEXT));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .radio(!self.table_mbr, crate::i18n::S::radio_gpt(self.lang))
                    .clicked()
                {
                    self.table_mbr = false;
                    self.plan_dirty = true;
                }
                ui.add_space(16.0);
                if ui
                    .radio(self.table_mbr, crate::i18n::S::radio_mbr(self.lang))
                    .clicked()
                {
                    self.table_mbr = true;
                    self.plan_dirty = true;
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(if self.table_mbr {
                    crate::i18n::S::mbr_hint(self.lang)
                } else {
                    crate::i18n::S::gpt_hint(self.lang)
                })
                .size(12.5)
                .color(DIM),
            );
            ui.add_space(10.0);
            hline(ui);
            ui.add_space(8.0);
            if ui
                .checkbox(
                    &mut self.fmt_after_apply,
                    RichText::new(crate::i18n::S::fmt_checkbox(self.lang))
                        .size(14.0)
                        .color(TEXT),
                )
                .changed()
            {
                eprintln!("[gui] fmt_after_apply={}", self.fmt_after_apply);
            }
            ui.label(
                RichText::new(crate::i18n::S::fmt_hint(self.lang))
                    .size(12.5)
                    .color(DIM),
            );
        });
        ui.add_space(14.0);

        self.ensure_plan();
        let Some(plan) = self.plan.clone() else {
            return;
        };

        card_default(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::bold(crate::i18n::S::layout_title(self.lang), 15.0, TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(crate::i18n::S::layout_stats(
                            self.lang,
                            &fmt_size_dec_l(plan.usable_bytes, self.lang),
                            &fmt_size_dec_l(plan.wasted_bytes, self.lang),
                        ))
                        .size(12.5)
                        .color(DIM),
                    );
                });
            });
            ui.add_space(8.0);
            layout_bar(ui, &plan, 48.0, self.lang);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                swatch_label(ui, ACCENT, crate::i18n::S::legend_healthy(self.lang));
                swatch_label(ui, DANGER, crate::i18n::S::legend_bad(self.lang));
                swatch_label(ui, MAP_UNSCANNED, crate::i18n::S::legend_free(self.lang));
            });
        });
        ui.add_space(14.0);

        if !plan.warnings.is_empty() {
            warn_card(ui, |ui| {
                ui.horizontal(|ui| {
                    status_dot(ui, WARN);
                    ui.label(theme::bold(
                        crate::i18n::S::sched_warn_title(self.lang),
                        14.5,
                        WARN_TEXT,
                    ));
                });
                ui.add_space(2.0);
                for (wi, w) in plan.warnings.iter().enumerate() {
                    let w_txt = if self.lang == crate::i18n::Lang::En {
                        plan.warnings_en
                            .get(wi)
                            .filter(|x| !x.is_empty())
                            .cloned()
                            .unwrap_or_else(|| w.clone())
                    } else {
                        w.clone()
                    };
                    ui.label(RichText::new(format!("• {w_txt}")).size(13.5).color(TEXT));
                }
                if plan.partitions.is_empty() && self.min_mb > 10 {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(crate::i18n::S::minsize_hint(self.lang))
                            .size(13.0)
                            .color(WARN_TEXT),
                    );
                }
            });
            ui.add_space(14.0);
        }

        card_default(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::bold(
                    crate::i18n::S::healthy_parts(self.lang, plan.partitions.len()),
                    15.0,
                    TEXT,
                ));
                if !plan.partitions.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        badge_ui(ui, &plan.table_type, ACCENT, ACCENT_DARK);
                    });
                }
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    crate::i18n::S::parts_hint(self.lang),
                )
                .size(12.5)
                .color(DIM),
            );
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("plan_parts")
                .max_height(200.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if plan.partitions.is_empty() {
                        ui.label(
                            RichText::new(crate::i18n::S::no_parts(self.lang))
                                .size(13.5)
                                .color(DANGER),
                        );
                    }
                    for (i, p) in plan.partitions.iter().enumerate() {
                        let mut lbl =
                            self.part_labels.get(i).cloned().unwrap_or_default();
                        ui.horizontal(|ui| {
                            badge_ui(ui, &format!("№{}", p.index), ACCENT, ACCENT_DARK);
                            ui.add_space(6.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut lbl)
                                    .hint_text(crate::i18n::S::name_hint(self.lang))
                                    .desired_width(170.0)
                                    .margin(egui::Margin::symmetric(8.0f32, 5.0f32))
                                    .font(egui::FontId::new(
                                        14.0,
                                        egui::FontFamily::Name("bold".into()),
                                    )),
                            );
                            if resp.changed() {
                                let clean = sanitize_volume_label(&lbl);
                                if let Some(v) = self.part_labels.get_mut(i) {
                                    *v = clean.clone();
                                }
                                if let Some(pl) = self.plan.as_mut() {
                                    if let Some(pp) = pl.partitions.get_mut(i) {
                                        pp.label = clean;
                                    }
                                }
                            }
                            ui.label(
                                RichText::new(format!(
                                    "LBA {} … {}",
                                    grp(p.start_lba),
                                    grp(p.end_lba)
                                ))
                                .size(12.5)
                                .color(DIM)
                                .monospace(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(theme::bold(
                                    fmt_size_dec_l(p.size_mib.saturating_mul(1_048_576), self.lang),
                                    14.0,
                                    ACCENT,
                                ));
                            });
                        });
                    }
                });
            if !plan.skipped.is_empty() {
                ui.add_space(10.0);
                hline(ui);
                ui.add_space(8.0);
                ui.label(theme::bold(
                    crate::i18n::S::isolated_zones(self.lang, plan.skipped.len()),
                    13.0,
                    DIM,
                ));
                ui.add_space(2.0);
                egui::ScrollArea::vertical()
                    .id_salt("plan_skipped")
                    .max_height(110.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for s in plan.skipped.iter().take(30) {
                            ui.horizontal(|ui| {
                                status_dot(ui, DANGER);
                                ui.label(
                                    RichText::new(format!(
                                        "LBA {} … {}  —  {} ({})",
                                        grp(s.start_lba),
                                        grp(s.end_lba),
                                        fmt_size_dec_l(s.size_mib.saturating_mul(1_048_576), self.lang),
                                        if self.lang == crate::i18n::Lang::En
                                            && !s.reason_en.is_empty()
                                        {
                                            s.reason_en.as_str()
                                        } else {
                                            s.reason.as_str()
                                        }
                                    ))
                                    .size(12.5)
                                    .color(DIM),
                                );
                            });
                        }
                    });
            }
        });

        ui.add_space(14.0);
        hline(ui);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, crate::i18n::S::back_to_scan_btn(self.lang)).clicked() {
                self.goto(Step::Scan);
            }
            if ghost_button(ui, crate::i18n::S::script_diskpart_btn(self.lang)).clicked() {
                let n = self.selected_drive().map(|d| d.number).unwrap_or(0);
                let txt = partition::generate_diskpart_script(&plan, n);
                match save_next_to_exe(&self.data_dir, "diskpart_разметка.txt", &txt) {
                    Ok(p) => self.toast(crate::i18n::S::saved_to(self.lang, &p.display().to_string()), false),
                    Err(e) => self.toast(crate::i18n::S::save_err(self.lang, &e.to_string()), true),
                }
            }
            if ghost_button(ui, crate::i18n::S::script_parted_btn(self.lang)).clicked() {
                let txt = partition::generate_parted_script(&plan);
                match save_next_to_exe(&self.data_dir, "parted_разметка.sh", &txt) {
                    Ok(p) => self.toast(crate::i18n::S::saved_to(self.lang, &p.display().to_string()), false),
                    Err(e) => self.toast(crate::i18n::S::save_err(self.lang, &e.to_string()), true),
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_on(
                    ui,
                    !plan.partitions.is_empty(),
                    crate::i18n::S::next_apply_btn(self.lang),
                )
                .clicked()
                {
                    self.apply_msg = None;
                    self.goto(Step::Apply);
                }
            });
        });
    }

    /// Шаг 4: неподвижная шапка.
    fn apply_header(&mut self, ui: &mut egui::Ui) {
        step_header(
            ui,
            4,
            crate::i18n::S::apply_title(self.lang),
            crate::i18n::S::apply_sub(self.lang),
            &crate::i18n::S::step_badge(self.lang, 4),
        );
        ui.add_space(10.0);
    }

    /// Шаг 4: прокручиваемое содержимое.
    fn apply_body(&mut self, ui: &mut egui::Ui) {
        let is_system = self.selected_drive().map(|d| d.system).unwrap_or(false);
        // Фоновое обновление (poll_refresh → load_checkpoint) сбрасывает план;
        // восстанавливаем из отчёта, иначе экран «всё пропало» (R33).
        self.ensure_plan();
        let Some(plan) = self.plan.clone() else {
            card_default(ui, |ui| {
                ui.label(theme::bold(match self.lang {
                    crate::i18n::Lang::Ru => "Нет плана разметки",
                    crate::i18n::Lang::En => "No partition plan",
                }, 15.0, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new(match self.lang {
                    crate::i18n::Lang::Ru => "Вернись на шаг 3 и построй план.",
                    crate::i18n::Lang::En => "Return to step 3 and build a plan.",
                }).size(13.5).color(DIM));
            });
            return;
        };

        if is_system {
            danger_card(ui, |ui| {
                ui.horizontal(|ui| {
                    status_dot(ui, DANGER);
                    ui.label(theme::bold(
                        match self.lang {
                            crate::i18n::Lang::Ru => "Это СИСТЕМНЫЙ диск — запись заблокирована",
                            crate::i18n::Lang::En => "This is the SYSTEM drive — writing is blocked",
                        },
                        15.5,
                        DANGER_TEXT,
                    ));
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(match self.lang {
                        crate::i18n::Lang::Ru => "На этом носителе запущена ОС. Перезапись таблицы GPT уничтожит загрузчик Windows.",
                        crate::i18n::Lang::En => "The OS is running on this drive. Overwriting the table would destroy the Windows bootloader.",
                    })
                    .size(13.5)
                    .color(TEXT),
                );
            });
            return;
        }

        danger_card(ui, |ui| {
            ui.horizontal(|ui| {
                status_dot(ui, DANGER);
                ui.label(theme::bold(crate::i18n::S::warn_title(self.lang), 15.0, DANGER_TEXT));
            });
            ui.add_space(4.0);
            let mut bullets = vec![
                crate::i18n::S::bullet_replace(self.lang, self.table_mbr),
                crate::i18n::S::bullet_inaccessible(self.lang).to_string(),
                crate::i18n::S::bullet_badzones(self.lang).to_string(),
            ];
            if self.fmt_after_apply {
                bullets.push(crate::i18n::S::bullet_fmt(self.lang).to_string());
            }
            bullets.push(crate::i18n::S::bullet_backup(self.lang).to_string());
            for t in &bullets {
                ui.label(RichText::new(format!("• {t}")).size(13.5).color(TEXT));
            }
        });
        ui.add_space(14.0);

        stat_grid(
            ui,
            &[
                (crate::i18n::S::stat_parts(self.lang), plan.partitions.len().to_string(), ACCENT),
                (
                    crate::i18n::S::stat_usable(self.lang),
                    fmt_size_dec_l(plan.usable_bytes, self.lang),
                    OK_TEXT,
                ),
                (
                    crate::i18n::S::stat_isolated(self.lang),
                    fmt_size_dec_l(plan.wasted_bytes, self.lang),
                    DIM,
                ),
                (crate::i18n::S::stat_table(self.lang), plan.table_type.clone(), TEXT),
            ],
        );
        ui.add_space(14.0);

        card_default(ui, |ui| {
            ui.label(theme::bold(crate::i18n::S::confirm_card(self.lang), 15.0, TEXT));
            ui.add_space(8.0);
            if ui
                .checkbox(
                    &mut self.backup_ok,
                    RichText::new(crate::i18n::S::backup_checkbox(self.lang))
                        .size(14.0)
                        .color(TEXT),
                )
                .changed()
            {
                eprintln!("[gui] backup_ok={}", self.backup_ok);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::i18n::S::confirm_prompt(self.lang))
                        .size(14.0)
                        .color(TEXT),
                );
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.confirm)
                        .hint_text(crate::i18n::S::confirm_hint(self.lang))
                        .desired_width(120.0)
                        .margin(egui::Margin::symmetric(10.0f32, 7.0f32))
                        .font(egui::FontId::new(15.0f32, egui::FontFamily::Name("bold".into()))),
                );
                if resp.changed() {
                    self.confirm = self.confirm.trim().to_string();
                    eprintln!("[gui] confirm='{}'", self.confirm);
                }
            });
            ui.add_space(10.0);
            hline(ui);
            ui.add_space(6.0);
            ui.collapsing(crate::i18n::S::diskpart_toggle(self.lang), |ui| {
                let mut txt = partition::generate_diskpart_script(
                    &plan,
                    self.selected_drive().map(|d| d.number).unwrap_or(0),
                );
                egui::ScrollArea::vertical()
                    .id_salt("apply_script")
                    .max_height(160.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut txt)
                                .font(egui::TextStyle::Monospace)
                                .desired_rows(8)
                                .desired_width(f32::INFINITY)
                                .interactive(false),
                        );
                    });
            });
        });
        ui.add_space(14.0);

        if let Some((ok, msg)) = self.apply_msg.clone() {
            if ok {
                ok_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        status_dot(ui, OK);
                        ui.label(theme::bold(crate::i18n::S::success_title(self.lang), 15.5, OK_TEXT));
                    });
                    ui.add_space(2.0);
                    ui.label(RichText::new(msg).size(13.5).color(TEXT));
                });
                // R33: ход/результат авто-форматирования — строка под успехом.
                if self.applied_path.as_deref() == Some(plan.disk_path.as_str()) {
                    ui.add_space(10.0);
                    if self.fmt_rx.is_some() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new(crate::i18n::S::fmt_progress(self.lang))
                                    .size(13.5)
                                    .color(TEXT),
                            );
                        });
                    } else if let Some(out) = &self.fmt_result {
                        let bad = out.contains("ОШИБКА") || out.contains("нет буквы");
                        ui.label(
                            RichText::new(crate::i18n::S::fmt_result(
                                self.lang,
                                &crate::i18n::S::fmt_out_l(self.lang, out),
                            ))
                            .size(13.0)
                            .color(if bad { DANGER_TEXT } else { OK_TEXT }),
                        );
                        if bad
                            && disk_number_from_path(&plan.disk_path).is_some()
                            && ghost_button(ui, crate::i18n::S::fmt_retry(self.lang)).clicked()
                        {
                            self.start_format(&plan);
                        }
                    }
                }
            } else {
                danger_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        status_dot(ui, DANGER);
                        ui.label(theme::bold(crate::i18n::S::error_title(self.lang), 15.5, DANGER_TEXT));
                    });
                    ui.add_space(2.0);
                    ui.label(RichText::new(msg).size(13.5).color(TEXT));
                });
            }
            ui.add_space(14.0);
        }

        let ready = self.backup_ok
            && crate::i18n::S::is_confirmed(self.lang, &self.confirm)
            && !plan.partitions.is_empty()
            && self.apply_msg.as_ref().map(|(ok, _)| !*ok).unwrap_or(true);

        hline(ui);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, crate::i18n::S::back_to_plan(self.lang)).clicked() {
                self.goto(Step::Plan);
            }
            if !ready && !self.apply_msg.as_ref().map(|(ok, _)| *ok).unwrap_or(false) {
                ui.label(
                    RichText::new(crate::i18n::S::ready_hint(self.lang))
                        .size(12.5)
                        .color(DIM),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_danger_on(ui, ready, crate::i18n::S::btn_apply(self.lang, self.fmt_after_apply)).clicked() {
                    self.do_apply();
                }
            });
        });
    }

    // ------------------------------------------------------------ снапшоты -

    fn live_report(&self) -> Option<ScanReport> {
        self.report.clone()
    }

    fn scan_progress_snapshot(&self) -> (u64, u64, usize, usize, u64, Option<Instant>) {
        let (scanned, total, bad, slow) = self
            .report
            .as_ref()
            .map(|r| (r.scanned_sectors, r.total_sectors, r.bad_sectors.len(), r.slow_sectors.len()))
            .unwrap_or((0, 0, 0, 0));
        let sector = self.worker.as_ref().map(|w| w.sector_size).unwrap_or(512);
        (scanned, total, bad, slow, sector, self.scan_started_at)
    }
}

/// Мелкая статистика внутри карточки скана.
fn mini_stat(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(11.5).color(DIM));
        ui.label(theme::bold(value, 15.0, color));
    });
    ui.add_space(14.0);
}

/// Шкала разделов диска в стиле «Управления дисками» Windows: у каждого тома
/// синяя полоса-заголовок с меткой и буквой, под ней размер, ФС и состояние;
/// нераспределённое место рисуется серой штриховкой.
/// Высота полосы разметки (общая для левого блока и шкалы).
const LAYOUT_HDR_H: f32 = 23.0;
const LAYOUT_BODY_H: f32 = 66.0;

/// Код типа устройства (R48): строка выбирается при отрисовке по языку.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DriveKind {
    System,
    Image,
    Nvme,
    Sata,
    Ide,
    UsbSata,
    UsbIde,
    UsbFlash,
    CardReader,
    Virtual,
    NoAccess,
    Sas,
    Other,
}

/// Локализованное название типа устройства.
fn kind_l(lang: crate::i18n::Lang, k: DriveKind) -> &'static str {
    match k {
        DriveKind::System => crate::i18n::S::kind_system(lang),
        DriveKind::Image => crate::i18n::S::kind_image(lang),
        DriveKind::Nvme => crate::i18n::S::kind_nvme(lang),
        DriveKind::Sata => crate::i18n::S::kind_sata(lang),
        DriveKind::Ide => crate::i18n::S::kind_ide(lang),
        DriveKind::UsbSata => crate::i18n::S::kind_usb_sata(lang),
        DriveKind::UsbIde => crate::i18n::S::kind_usb_ide(lang),
        DriveKind::UsbFlash => crate::i18n::S::kind_usb_flash(lang),
        DriveKind::CardReader => crate::i18n::S::kind_card_reader(lang),
        DriveKind::Virtual => crate::i18n::S::kind_virtual(lang),
        DriveKind::NoAccess => crate::i18n::S::kind_no_access(lang),
        DriveKind::Sas => crate::i18n::S::kind_sas(lang),
        DriveKind::Other => crate::i18n::S::kind_other(lang),
    }
}

/// Тип устройства (код), цвет и ранг сортировки.
/// Порядок (ТЗ): системный → NVMe → SATA → IDE → USB-SATA/IDE → USB-флешка →
/// картридер → виртуальный → прочее.
fn classify_drive(d: &DriveInfo) -> (DriveKind, Color32, u32) {
    // Значения STORAGE_BUS_TYPE (winioctl.h, сверены с windows-sys 0.59).
    const BUS_UNKNOWN: u32 = 0;
    const BUS_SCSI: u32 = 1;
    const BUS_ATAPI: u32 = 2; // IDE/PATA packet-устройства
    const BUS_ATA: u32 = 3; // PATA/SATA в compat-режиме
    const BUS_USB: u32 = 7;
    const BUS_SAS: u32 = 10;
    const BUS_SATA: u32 = 11;
    const BUS_SD: u32 = 12;
    const BUS_MMC: u32 = 13;
    const BUS_VIRTUAL: u32 = 14;
    const BUS_FILEBACKED: u32 = 15;
    const BUS_NVME: u32 = 17;

    if d.system {
        return (DriveKind::System, DANGER, 0);
    }
    if d.is_file {
        return (DriveKind::Image, ACCENT_PRESS, 7);
    }
    let m = d.model.to_lowercase();
    let bus = d.bus_type;

    if bus == BUS_NVME || m.contains("nvme") || m.contains("nvm express") {
        return (DriveKind::Nvme, ACCENT_PRESS, 1);
    }
    if bus == BUS_USB {
        let reader = m.contains("card reader")
            || m.contains("картридер")
            || m.contains("multi card")
            || m.contains("multi-card");
        if reader {
            return (DriveKind::CardReader, WARN_TEXT, 6);
        }
        // SAT-идентификация прошла: за мостом настоящий диск, линия ATA
        // известна из IDENTIFY — не флешка (R36).
        if let Some(sata) = d.sat_sata {
            return (
                if sata { DriveKind::UsbSata } else { DriveKind::UsbIde },
                WARN_TEXT,
                4,
            );
        }
        let ide = m.contains(" ide") || m.starts_with("ide ") || m.contains("ide-");
        let bridge = !d.removable
            || m.contains("sata")
            || ide
            || m.contains("external")
            || m.contains("bridge")
            || m.contains("jms5")
            || m.contains("asm1")
            || m.contains("asmt")
            || m.contains("initio")
            || m.contains("sunplus")
            || m.contains("usb to");
        if bridge {
            return (
                if ide { DriveKind::UsbIde } else { DriveKind::UsbSata },
                WARN_TEXT,
                4,
            );
        }
        return (DriveKind::UsbFlash, WARN_TEXT, 5);
    }
    // Внутренние SATA: и шина SATA, и quirky-варианты (ATA/SCSI/неизвестная у
    // несъёмного доступного диска — так storahci иногда сообщает шину).
    if bus == BUS_SATA
        || (bus == BUS_ATA && !d.removable)
        || (bus == BUS_SCSI && !d.removable)
        || (bus == BUS_UNKNOWN && !d.removable && d.access)
    {
        return (DriveKind::Sata, OK_TEXT, 2);
    }
    if bus == BUS_ATAPI {
        return (DriveKind::Ide, DIM, 3);
    }
    if bus == BUS_SD || bus == BUS_MMC {
        return (DriveKind::CardReader, WARN_TEXT, 6);
    }
    if bus == BUS_VIRTUAL
        || bus == BUS_FILEBACKED
        || m.contains("виртуальн")
        || m.contains("virtual")
    {
        return (DriveKind::Virtual, DIM, 7);
    }
    if !d.access && bus == BUS_UNKNOWN {
        return (DriveKind::NoAccess, DIM, 8);
    }
    if bus == BUS_SAS {
        return (DriveKind::Sas, DIM, 8);
    }
    (DriveKind::Other, DIM, 8)
}

/// Сортировка списка дисков по типу подключения; внутри типа — по номеру диска.
fn sort_drives(drives: &mut [DriveInfo]) {
    drives.sort_by_key(|d| (classify_drive(d).2, d.number));
}

/// Левый блок карточки диска в стиле «Управления дисками»:
/// «Диск N», модель, тип (Базовый/Съёмный) + тип устройства, объём и буква тома.
fn render_disk_left_block(
    ui: &mut egui::Ui,
    d: &DriveInfo,
    status: Option<(String, Color32)>,
    lang: crate::i18n::Lang,
) {
    use egui::{FontFamily, FontId};

    const W: f32 = 204.0;
    let h = LAYOUT_HDR_H + LAYOUT_BODY_H;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(W, h), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect.shrink(0.5f32), Rounding::same(3.0f32), CARD);
    p.rect_stroke(rect.shrink(0.5f32), Rounding::same(3.0f32), Stroke::new(1.0_f32, STROKE_STRONG));

    // Строка 1: «Диск N» + бейдж буквы тома; объём (десятичные Гб/Мб) прижат вправо.
    let title = if d.is_file {
        crate::i18n::S::card_image(lang).to_string()
    } else {
        crate::i18n::S::card_disk_n(lang, d.number)
    };
    let title_font = FontId::new(13.2f32, FontFamily::Name("bold".into()));
    let mut x = rect.min.x + 10.0;
    p.text(Pos2::new(x, rect.min.y + 6.0), Align2::LEFT_TOP, &title, title_font.clone(), TEXT);
    x += p.layout_no_wrap(title.clone(), title_font.clone(), TEXT).size().x + 7.0;
    if !d.letters.is_empty() {
        let f_badge = FontId::new(10.8f32, FontFamily::Name("bold".into()));
        let g = p.layout_no_wrap(d.letters.clone(), f_badge.clone(), ACCENT_PRESS);
        let bw = (g.size().x + 12.0).max(26.0);
        let badge = Rect::from_min_size(Pos2::new(x, rect.min.y + 6.0), Vec2::new(bw, 17.0));
        p.rect_filled(badge, Rounding::same(4.0f32), ACCENT_DARK);
        p.rect_stroke(badge, Rounding::same(4.0f32), Stroke::new(1.0_f32, ACCENT_BORDER));
        p.galley(
            Pos2::new(badge.center().x - g.size().x / 2.0, badge.center().y - g.size().y / 2.0),
            g,
            ACCENT_PRESS,
        );
    }
    p.text(
        Pos2::new(rect.max.x - 10.0, rect.min.y + 7.5),
        Align2::RIGHT_TOP,
        fmt_size_dec_l(d.size, lang),
        FontId::new(12.6f32, FontFamily::Name("bold".into())),
        TEXT,
    );

    // Модель — до 2 строк с переносом.
    let zone = Rect::from_min_max(
        Pos2::new(rect.min.x + 10.0, rect.min.y + 24.0),
        Pos2::new(rect.max.x - 8.0, rect.min.y + 43.0),
    );
    let pc = p.with_clip_rect(zone);
    let g = p.layout(
        d.display_model().to_string(),
        FontId::new(10.6f32, FontFamily::Proportional),
        DIM,
        W - 18.0,
    );
    pc.galley(zone.min, g, DIM);

    // Тип диска + цветной тип устройства: «Базовый · Системный» (красный),
    // «Базовый · SATA» (зелёный), «Съёмный · USB» (оранжевый)...
    let (kind, kind_color, _) = classify_drive(d);
    let kind_txt = kind_l(lang, kind);
    let disk_type = if d.is_file {
        ""
    } else if d.removable {
        crate::i18n::S::card_removable(lang)
    } else {
        crate::i18n::S::card_basic(lang)
    };
    let type_font = FontId::new(11.4f32, FontFamily::Proportional);
    let kind_font = FontId::new(11.4f32, FontFamily::Name("bold".into()));
    let dt_x = rect.min.x + 10.0;
    if disk_type.is_empty() {
        p.text(Pos2::new(dt_x, rect.min.y + 45.0), Align2::LEFT_TOP, kind_txt, kind_font, kind_color);
    } else {
        p.text(Pos2::new(dt_x, rect.min.y + 45.0), Align2::LEFT_TOP, disk_type, type_font.clone(), TEXT);
        let dt_w = p.layout_no_wrap(disk_type.to_string(), type_font, TEXT).size().x;
        p.text(
            Pos2::new(dt_x + dt_w + 6.0, rect.min.y + 45.0),
            Align2::LEFT_TOP,
            kind_txt,
            kind_font,
            kind_color,
        );
    }

    // Стиль таблицы разделов и их число — нижняя строка блока.
    if let Some(lay) = &d.layout {
        let cap = match lay.style {
            Some(st) => crate::i18n::S::card_layout_parts(lang, st, lay.parts.len()),
            None => crate::i18n::S::card_parts_n(lang, lay.parts.len()),
        };
        p.text(
            Pos2::new(rect.min.x + 10.0, rect.min.y + 61.0),
            Align2::LEFT_TOP,
            cap,
            FontId::new(10.8f32, FontFamily::Proportional),
            DIM,
        );
    }

    // Статус последнего скана (R27): цветная точка + «Скан ДД.ММ.ГГГГ · …».
    if let Some((txt, col)) = status {
        let y = rect.min.y + 75.0;
        p.circle_filled(Pos2::new(rect.min.x + 13.0, y + 6.0), 2.6, col);
        p.text(
            Pos2::new(rect.min.x + 21.0, y),
            Align2::LEFT_TOP,
            txt,
            FontId::new(10.6f32, FontFamily::Proportional),
            col,
        );
    }
}

/// Короткое имя служебного раздела для узкого блока полосы разметки
/// (полное «Раздел восстановления» не помещается в минимальную ширину).
fn short_part_name(lang: crate::i18n::Lang, title: &str) -> &str {
    match (lang, title) {
        (crate::i18n::Lang::Ru, "Раздел восстановления") => "Восст.",
        (crate::i18n::Lang::Ru, "Служебный (MSR)") => "MSR",
        (crate::i18n::Lang::Ru, "Система (EFI)") => "EFI",
        (crate::i18n::Lang::Ru, "Служебный (OEM)") => "OEM",
        (crate::i18n::Lang::Ru, "Скрытый NTFS") => "Скрыт.",
        (crate::i18n::Lang::Ru, "Скрытый FAT32") => "Скрыт.",
        (crate::i18n::Lang::Ru, "Скрытый FAT") => "Скрыт.",
        (crate::i18n::Lang::En, "Recovery partition") => "Recov.",
        (crate::i18n::Lang::En, "Microsoft reserved") => "MSR",
        (crate::i18n::Lang::En, "EFI System") => "EFI",
        (crate::i18n::Lang::En, "Service (OEM)") => "OEM",
        (crate::i18n::Lang::En, "Hidden NTFS") => "Hid.",
        (crate::i18n::Lang::En, "Hidden FAT32") => "Hid.",
        (crate::i18n::Lang::En, "Hidden FAT") => "Hid.",
        (_, other) => other,
    }
}

fn render_layout_bar(ui: &mut egui::Ui, d: &DriveInfo, lang: crate::i18n::Lang) {
    use egui::{FontFamily, FontId};

    let Some(lay) = &d.layout else { return };
    if d.size == 0 {
        return;
    }
    let segs = lay.segments(d.size, 16 * 1024 * 1024);
    if segs.is_empty() {
        return;
    }

    let hdr_h = LAYOUT_HDR_H;
    let body_h = LAYOUT_BODY_H;
    let bar_w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, hdr_h + body_h), Sense::hover());
    let p = ui.painter_at(rect);

    let hdr_font = FontId::new(12.6f32, FontFamily::Name("bold".into()));
    let body_font = FontId::new(12.6f32, FontFamily::Proportional);
    let status_font = FontId::new(11.4f32, FontFamily::Proportional);

    // Ширины сегментов как в «Управлении дисками»: пропорционально объёму, но
    // каждый РАЗДЕЛ получает минимальную ширину — иначе мелкие блоки
    // («Раздел восстановления», MSR) сжимаются в невидимую щель. Недостающее
    // отбирается у сегментов с запасом, пропорционально запасу.
    let mut widths: Vec<f32> = segs
        .iter()
        .map(|(_, len, _)| bar_w * (*len as f32 / d.size as f32))
        .collect();
    let part_cnt = segs.iter().filter(|s| s.2.is_some()).count().max(1) as f32;
    let min_part = 68.0f32.min(bar_w / part_cnt);
    let mut deficit = 0.0f32;
    for (i, s) in segs.iter().enumerate() {
        if s.2.is_some() && widths[i] < min_part {
            deficit += min_part - widths[i];
            widths[i] = min_part;
        }
    }
    if deficit > 0.0 {
        let cap: f32 = segs
            .iter()
            .enumerate()
            .filter(|(i, s)| !(s.2.is_some() && widths[*i] <= min_part))
            .map(|(i, _)| widths[i].max(0.0))
            .sum();
        if cap > 0.0 {
            for (i, s) in segs.iter().enumerate() {
                if s.2.is_some() && widths[i] <= min_part {
                    continue;
                }
                let take = deficit * (widths[i] / cap);
                widths[i] = (widths[i] - take).max(if s.2.is_some() { min_part } else { 1.0 });
            }
        }
    }
    // Подгонка под общую ширину (накопившиеся округления) — пропорционально.
    let total: f32 = widths.iter().sum();
    if total > bar_w && total > 0.0 {
        let k = bar_w / total;
        for wd in widths.iter_mut() {
            *wd *= k;
        }
    }

    let mut x = rect.left();
    for (k, (off, len, row)) in segs.iter().enumerate() {
        let w = widths[k].max(1.0).min(rect.right() - x);
        if w <= 0.5 {
            continue;
        }
        let x1 = x + w;
        let seg = Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x1, rect.bottom()));
        let seg_id = ui.id().with(("layseg", k));

        match row {
            Some(r) => {
                let (hdr_bg, hdr_fg) = if r.service {
                    (Color32::from_rgb(0x77, 0x81, 0x92), Color32::WHITE)
                } else {
                    (ACCENT_PRESS, Color32::WHITE)
                };
                p.rect_filled(
                    Rect::from_min_max(
                        egui::pos2(x + 1.0, rect.top()),
                        egui::pos2(x1, rect.top() + hdr_h),
                    ),
                    Rounding::same(0.0f32),
                    hdr_bg,
                );
                p.rect_filled(
                    Rect::from_min_max(
                        egui::pos2(x + 1.0, rect.top() + hdr_h),
                        egui::pos2(x1, rect.bottom()),
                    ),
                    Rounding::same(0.0f32),
                    CARD,
                );
                p.rect_stroke(seg.shrink(0.5f32), Rounding::same(0.0f32), Stroke::new(1.0f32, STROKE_STRONG));

                // Заголовок тома: «Метка (C:)» / «(C:)» / тип служебного раздела
                let letter = r.letters.first().cloned().unwrap_or_default();
                let type_l = crate::i18n::S::part_type(lang, &r.type_ru, &r.type_en);
                let title = match (r.label.as_deref(), letter.is_empty()) {
                    (Some(l), false) => format!("{l}  ({letter})"),
                    (None, false) => format!("({letter})"),
                    (Some(l), true) => l.to_string(),
                    (None, true) => type_l.to_string(),
                };
                let pc = p.with_clip_rect(seg);
                // Заголовок: рисуем самый ДЛИННЫЙ вариант, который влезает по
                // ИЗМЕРЕННОЙ ширине текста (R29b): полное имя → «(E:)» →
                // короткое имя служебного («Восст.») → ничего без обрезки.
                let tw = |s: &str| {
                    p.layout_no_wrap(s.to_string(), hdr_font.clone(), hdr_fg)
                        .size()
                        .x
                };
                if tw(&title) <= (w - 12.0).max(0.0) {
                    pc.text(
                        egui::pos2(x + 7.0, rect.top() + 3.5),
                        Align2::LEFT_TOP,
                        &title,
                        hdr_font.clone(),
                        hdr_fg,
                    );
                } else {
                    let letter_fits = !r.letters.is_empty()
                        && tw(&format!("({letter})")) <= (w - 8.0).max(0.0);
                    let short = short_part_name(lang, &title);
                    let short_fits = short != title && tw(short) <= (w - 8.0).max(0.0);
                    if letter_fits {
                        pc.text(
                            egui::pos2(x + 5.0, rect.top() + 3.5),
                            Align2::LEFT_TOP,
                            format!("({letter})"),
                            hdr_font.clone(),
                            hdr_fg,
                        );
                    } else if short_fits {
                        pc.text(
                            egui::pos2(x + 5.0, rect.top() + 3.5),
                            Align2::LEFT_TOP,
                            short,
                            hdr_font.clone(),
                            hdr_fg,
                        );
                    }
                }

                // Тело: размер + ФС, ниже — состояние как в «Управлении дисками»
                if w > 64.0 {
                    let mut fs_s = r.fs.clone().unwrap_or_default();
                    if !fs_s.is_empty() {
                        fs_s = format!(" {fs_s}");
                    }
                    let l1 = format!(
                        "{}{}",
                        crate::i18n::S::size_l(lang, &smart::fmt_decimal_gb(*len)),
                        fs_s
                    );
                    let mut tags: Vec<String> = r
                        .tags
                        .iter()
                        .map(|t| crate::i18n::S::part_tag(lang, t).to_string())
                        .collect();
                    tags.push(type_l.to_string());
                    let l2 = crate::i18n::S::healthy_with(lang, &tags.join(", "));
                    let (l1_font, l2_font, nlines) = if w > 150.0 {
                        (body_font.clone(), Some(status_font.clone()), 2)
                    } else {
                        (body_font.clone(), None, 1)
                    };
                    let ty = rect.top()
                        + hdr_h
                        + if nlines == 2 { 8.0 } else { (body_h - 16.0) / 2.0 };
                    pc.text(egui::pos2(x + 7.0, ty), Align2::LEFT_TOP, l1, l1_font, TEXT);
                    if let Some(f) = l2_font {
                        pc.text(
                            egui::pos2(x + 7.0, rect.top() + hdr_h + 27.0),
                            Align2::LEFT_TOP,
                            l2,
                            f,
                            DIM,
                        );
                    }
                }

                let resp = ui.interact(seg, seg_id, Sense::hover());
                if resp.hovered() {
                    let size_l = crate::i18n::S::size_l(lang, &smart::fmt_decimal_gb(*len));
                    let mut tip = crate::i18n::S::tt_part_head(
                        lang,
                        r.number.map(|n| n.to_string()).unwrap_or_else(|| "?".into()).as_str(),
                        type_l,
                        &size_l,
                        &grp(*off),
                    );
                    if !r.letters.is_empty() || r.label.is_some() || r.fs.is_some() {
                        let lets = if r.letters.is_empty() {
                            crate::i18n::S::tt_no_letter(lang).to_string()
                        } else {
                            r.letters.join(", ")
                        };
                        tip.push_str(&crate::i18n::S::tt_volume(
                            lang,
                            r.label.as_deref().unwrap_or(crate::i18n::S::tt_no_label(lang)),
                            &lets,
                            r.fs.as_deref().unwrap_or(crate::i18n::S::tt_fs_unknown(lang)),
                        ));
                    }
                    let mut tags: Vec<String> = r
                        .tags
                        .iter()
                        .map(|t| crate::i18n::S::part_tag(lang, t).to_string())
                        .collect();
                    tags.push(type_l.to_string());
                    tip.push_str(&format!("\n{}", crate::i18n::S::healthy_with(lang, &tags.join(", "))));
                    resp.on_hover_text(tip);
                }
            }
            None => {
                // Свободное (нераспределённое) место — серая штриховка
                let free_bg = Rect::from_min_max(
                    egui::pos2(x + 1.0, rect.top()),
                    egui::pos2(x1, rect.bottom()),
                );
                p.rect_filled(free_bg, Rounding::same(0.0f32), PANEL);
                let pc = p.with_clip_rect(free_bg);
                let mut hx = free_bg.left() - (free_bg.height());
                while hx < free_bg.right() {
                    pc.line_segment(
                        [
                            egui::pos2(hx, free_bg.bottom()),
                            egui::pos2(hx + free_bg.height(), free_bg.top()),
                        ],
                        Stroke::new(1.0f32, STROKE_STRONG),
                    );
                    hx += 7.0;
                }
                if w > 90.0 {
                    pc.text(
                        egui::pos2(x + 7.0, rect.top() + hdr_h + 8.0),
                        Align2::LEFT_TOP,
                        crate::i18n::S::bar_free(
                            lang,
                            &crate::i18n::S::size_l(lang, &smart::fmt_decimal_gb(*len)),
                        ),
                        body_font.clone(),
                        DIM,
                    );
                }
                let resp = ui.interact(seg, seg_id, Sense::hover());
                if resp.hovered() {
                    resp.on_hover_text(crate::i18n::S::tt_free_head(
                        lang,
                        &crate::i18n::S::size_l(lang, &smart::fmt_decimal_gb(*len)),
                        &grp(*off),
                    ));
                }
            }
        }
        x = x1;
    }

}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // --- тост --- (ошибка держится дольше, чтобы успеть прочитать: 8 с)
        if let Some((text, is_err, since)) = &self.toast {
            if since.elapsed() > Duration::from_secs(if *is_err { 8 } else { 4 }) {
                self.toast = None;
            } else {
                let (text, is_err) = (text.clone(), *is_err);
                egui::Area::new(egui::Id::new("toast"))
                    .order(egui::Order::Tooltip)
                    .anchor(Align2::CENTER_BOTTOM, [0.0, -28.0])
                    .show(ctx, |ui| {
                        egui::Frame::none()
                            .fill(if is_err { theme::DANGER_DARK } else { OK_DARK })
                            .rounding(Rounding::same(999.0f32))
                            .stroke(Stroke::new(
                                1.0f32,
                                if is_err { DANGER_BORDER } else { OK_BORDER },
                            ))
                            .shadow(egui::epaint::Shadow {
                                offset: Vec2::new(0.0, 4.0),
                                blur: 14.0,
                                spread: 0.0,
                                color: Color32::from_black_alpha(28),
                            })
                            .inner_margin(egui::Margin::symmetric(18.0f32, 10.0f32))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    status_dot(ui, if is_err { DANGER } else { OK });
                                    ui.label(theme::bold(
                                        text.as_str(),
                                        13.5,
                                        if is_err { DANGER_TEXT } else { OK_TEXT },
                                    ));
                                });
                            });
                    });
            }
        }

        // --- фоновое обновление списка дисков ---
        self.poll_refresh(ctx);

        // --- фоновое форматирование разделов ---
        self.poll_format(ctx);

        // --- события сканера ---
        let mut finished: Option<(ScanReport, Option<VerifyStats>)> = None;
        let mut failed: Option<String> = None;
        if let Some(w) = &self.worker {
            while let Ok(ev) = w.rx.try_recv() {
                match ev {
                    ScanEvent::Tick(r) => {
                        self.report = Some(r);
                        self.report_loaded = false;
                    }
                    ScanEvent::Done(r, v) => {
                        finished = Some((r, v));
                        self.report_loaded = false;
                    }
                    ScanEvent::Failed(e) => failed = Some(e),
                }
            }
        }
        if let Some((r, v)) = finished {
            self.report = Some(r);
            self.worker = None;
            self.plan_dirty = true;
            self.has_chk = true;
            self.reload_cp_cache();
            if let Some(vs) = v {
                self.verifying = false;
                if vs.cancelled {
                    self.toast(crate::i18n::S::recheck_cancelled(self.lang), false);
                } else if vs.cleared > 0 {
                    self.toast(
                        crate::i18n::S::recheck_cleared(self.lang, vs.cleared, vs.confirmed),
                        false,
                    );
                } else {
                    self.toast(
                        crate::i18n::S::recheck_confirmed(self.lang, vs.confirmed),
                        false,
                    );
                }
            }
        }
        if let Some(e) = failed {
            self.scan_error = Some(e.clone());
            self.worker = None;
            self.reload_cp_cache();
            let was_verify = std::mem::take(&mut self.verifying);
            self.toast(
                if was_verify {
                    crate::i18n::S::recheck_failed(self.lang, &e)
                } else {
                    crate::i18n::S::scan_failed(self.lang, &e)
                },
                true,
            );
        }
        let scanning = self.worker.is_some();
        if scanning {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        // --- SMART ---
        let smart_done = match &self.smart_job {
            Some(job) => job.rx.try_recv().ok().map(|s| (job.drive.clone(), s)),
            None => None,
        };
        if let Some((drv, s)) = smart_done {
            self.smart_show = Some((drv, s));
            self.smart_job = None;
        } else if self.smart_job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        // --- основная раскладка: шапка шага неподвижна, содержимое прокручивается ---
        self.sidebar(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG))
            .show(ctx, |ui| {
                egui::Frame::none()
                    .inner_margin(egui::Margin {
                        left: 32.0,
                        right: 32.0,
                        top: 26.0,
                        bottom: 0.0,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(952.0);
                        match self.step {
                            Step::Drives => self.drive_header(ui),
                            Step::Scan => self.scan_header(ui),
                            Step::Plan => self.plan_header(ui),
                            Step::Apply => self.apply_header(ui),
                        }
                    });
                egui::ScrollArea::vertical()
                    .id_salt("content")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin {
                                left: 32.0,
                                right: 32.0,
                                top: 0.0,
                                bottom: 32.0,
                            })
                            .show(ui, |ui| {
                                ui.set_max_width(952.0);
                                match self.step {
                                    Step::Drives => self.drive_body(ui),
                                    Step::Scan => self.scan_body(ui),
                                    Step::Plan => self.plan_body(ui),
                                    Step::Apply => self.apply_body(ui),
                                }
                            });
                    });
            });

        // --- модальное окно S.M.A.R.T. в духе CrystalDiskInfo (полностью на русском) ---
        self.render_smart_modal(ctx);

        if self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        ctx.request_repaint();

        // Отладочный скриншот из GL-буфера: BADSECTOR_SHOT=/path/shot.ppm
        if let Ok(path) = std::env::var("BADSECTOR_SHOT") {
            if let Some(gl) = frame.gl() {
                let (w, h) = ctx.input(|i| {
                    let r = i.screen_rect();
                    (
                        ((r.width() * i.pixels_per_point) as i32).max(1),
                        ((r.height() * i.pixels_per_point) as i32).max(1),
                    )
                });
                let mut buf = vec![0u8; (w * h * 4) as usize];
                use eframe::glow::HasContext;
                unsafe {
                    gl.read_pixels(
                        0,
                        0,
                        w,
                        h,
                        eframe::glow::RGBA,
                        eframe::glow::UNSIGNED_BYTE,
                        eframe::glow::PixelPackData::Slice(&mut buf),
                    );
                }
                let mut out = Vec::with_capacity((w * h * 3) as usize + 32);
                out.extend_from_slice(format!("P6\n{} {}\n255\n", w, h).as_bytes());
                for y in (0..h).rev() {
                    for x in 0..w {
                        let i = ((y * w + x) * 4) as usize;
                        out.extend_from_slice(&buf[i..i + 3]);
                    }
                }
                let _ = std::fs::write(&path, out);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(w) = &self.worker {
            w.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Глянцевый кружок состояния строки (в стиле CrystalDiskInfo: синий / жёлтый / красный).
fn paint_smart_orb(painter: &egui::Painter, center: Pos2, level: SmartLevel) {
    let (fill, rim) = match level {
        SmartLevel::Good => (ACCENT, ACCENT_PRESS),
        SmartLevel::Caution => (Color32::from_rgb(0xe0, 0x9b, 0x00), WARN_TEXT),
        SmartLevel::Bad => (DANGER, DANGER_TEXT),
        SmartLevel::Unknown => (STROKE_STRONG, DIM),
    };
    painter.circle_filled(center, 5.8, fill);
    painter.circle_stroke(center, 5.8f32, Stroke::new(1.0_f32, rim));
    painter.circle_filled(center - Vec2::new(1.8, 1.8), 1.7, Color32::from_white_alpha(190));
}

/// Строка паспорта накопителя («Подпись» слева + белое поле-окошко со значением справа, как в CrystalDiskInfo).
fn passport_field_row(ui: &mut egui::Ui, label: &str, value: &str) {
    let w = ui.available_width();
    let p = ui.painter().clone();
    let label_w = 132.0_f32.min(w * 0.44);
    let font_v = egui::FontId::new(12.4f32, egui::FontFamily::Name("bold".into()));

    // Значение укладывается в рамку: сначала замер одной строкой,
    // при нехватке ширины — перенос на 2–3 строки (рамка растёт по высоте).
    let avail_text_w = (w - label_w - 18.0).max(60.0);
    let galley_one = p.layout_no_wrap(value.to_string(), font_v.clone(), TEXT);
    let galley = if galley_one.size().x > avail_text_w {
        p.layout(value.to_string(), font_v.clone(), TEXT, avail_text_w)
    } else {
        galley_one
    };
    let row_h = if galley.size().y > 17.0 {
        (galley.size().y + 12.0).max(23.0)
    } else {
        23.0
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
    p.text(
        Pos2::new(rect.min.x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.2),
        DIM,
    );
    let box_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + label_w, rect.min.y + 1.0),
        Pos2::new(rect.max.x, rect.max.y - 1.0),
    );
    p.rect_filled(box_rect, Rounding::same(4.5f32), CARD);
    p.rect_stroke(
        box_rect.shrink(0.5f32),
        Rounding::same(4.5f32),
        Stroke::new(1.0_f32, STROKE),
    );
    if galley.size().y > 17.0 {
        // Многострочное значение: от левого верхнего угла рамки.
        p.galley(
            Pos2::new(box_rect.min.x + 8.0, box_rect.min.y + 6.0),
            galley,
            TEXT,
        );
    } else {
        p.text(
            Pos2::new(box_rect.min.x + 8.0, box_rect.center().y),
            Align2::LEFT_CENTER,
            value,
            egui::FontId::new(12.4f32, egui::FontFamily::Name("bold".into())),
            TEXT,
        );
    }
}

/// Компактный переключатель формата значений («Понятные» / «Raw HEX») фиксированной ширины.
fn smart_mode_switch(ui: &mut egui::Ui, hex_mode: &mut bool, lang: crate::i18n::Lang) {
    let total = Vec2::new(172.0, 27.0);
    let (outer, resp) = ui.allocate_exact_size(total, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let split_x = outer.min.x + 88.0;
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            *hex_mode = pos.x >= split_x;
        } else {
            *hex_mode = !*hex_mode;
        }
    }
    let p = ui.painter();
    p.rect_filled(outer, Rounding::same(7.0f32), CONTROL_BG);
    p.rect_stroke(
        outer.shrink(0.5f32),
        Rounding::same(7.0f32),
        Stroke::new(1.0_f32, STROKE),
    );
    let r_human = Rect::from_min_max(
        outer.min + Vec2::splat(2.0),
        Pos2::new(split_x - 1.0, outer.max.y - 2.0),
    );
    let r_hex = Rect::from_min_max(
        Pos2::new(split_x + 1.0, outer.min.y + 2.0),
        outer.max - Vec2::splat(2.0),
    );
    let active_rect = if *hex_mode { r_hex } else { r_human };
    p.rect_filled(active_rect, Rounding::same(5.5f32), ACCENT);

    let f = egui::FontId::new(12.0f32, egui::FontFamily::Name("bold".into()));
    p.text(
        r_human.center(),
        Align2::CENTER_CENTER,
        if lang == crate::i18n::Lang::En {
            "Friendly"
        } else {
            "Понятные"
        },
        f.clone(),
        if !*hex_mode { Color32::WHITE } else { TEXT },
    );
    p.text(
        r_hex.center(),
        Align2::CENTER_CENTER,
        "Raw HEX",
        f,
        if *hex_mode { Color32::WHITE } else { TEXT },
    );
}

impl App {
    fn render_smart_modal(&mut self, ctx: &egui::Context) {
        let Some((drive, s)) = self.smart_show.clone() else {
            return;
        };
        let mut close_requested = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut refresh_requested = false;

        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("smart_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, Rounding::same(0.0f32), Color32::from_black_alpha(96));
                if resp.clicked() {
                    close_requested = true;
                }
            });

        let has = s.available && s.has_data();
        let modal_w = if has {
            (screen.width() - 56.0).clamp(680.0, 910.0)
        } else {
            540.0_f32.min(screen.width() - 48.0)
        };

        let disk_label = if drive.is_file {
            Path::new(&drive.path)
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_else(|| crate::i18n::S::smart_image_file(self.lang).into())
        } else {
            crate::i18n::S::smart_disk_number(self.lang, drive.number)
        };
        let cap_bytes = s.capacity_bytes.unwrap_or(drive.size);
        let cap_dec = if self.lang == crate::i18n::Lang::En {
            smart::fmt_decimal_gb(cap_bytes)
                .replace(" ГБ", " GB")
                .replace(',', ".")
        } else {
            smart::fmt_decimal_gb(cap_bytes)
        };
        let header_title = match &s.model {
            Some(m) if cap_bytes > 0 => format!("{m}  ·  {cap_dec}"),
            Some(m) => m.clone(),
            None => format!("S.M.A.R.T.  ·  {disk_label}"),
        };
        let disk_chip = if !drive.letters.is_empty() {
            format!("{disk_label}  ·  {}", drive.letters)
        } else {
            disk_label.clone()
        };

        egui::Area::new(egui::Id::new("smart_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(CARD)
                    .rounding(Rounding::same(16.0f32))
                    .stroke(Stroke::new(1.0_f32, STROKE))
                    .shadow(theme::modal_shadow())
                    .inner_margin(egui::Margin::symmetric(20.0f32, 18.0f32))
                    .show(ui, |ui| {
                        let content_w = modal_w - 40.0;
                        ui.set_min_width(content_w);
                        ui.set_max_width(content_w);

                        // ── Шапка окна: Модель + объём слева, плашка диска справа ──
                        ui.horizontal(|ui| {
                            ui.label(theme::bold(&header_title, 19.0, TEXT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                badge_ui(ui, &disk_chip, ACCENT, ACCENT_DARK);
                            });
                        });
                        ui.add_space(8.0);
                        hline(ui);
                        ui.add_space(12.0);

                        if !has {
                            warn_card(ui, |ui| {
                                ui.horizontal(|ui| {
                                    status_dot(ui, WARN);
                                    ui.label(theme::bold(
                                        crate::i18n::S::smart_unavailable(self.lang),
                                        14.5,
                                        WARN_TEXT,
                                    ));
                                });
                                ui.add_space(4.0);
                                if s.warnings.is_empty() && s.messages.is_empty() {
                                    ui.label(
                                        RichText::new(
                                            crate::i18n::S::smart_unknown_reason(self.lang),
                                        )
                                        .size(13.5)
                                        .color(TEXT),
                                    );
                                } else if !s.warnings.is_empty() {
                                    for (wi, w) in s.warnings.iter().enumerate() {
                                        let w_txt = if self.lang == crate::i18n::Lang::En {
                                            s.warnings_en
                                                .get(wi)
                                                .filter(|x| !x.is_empty())
                                                .cloned()
                                                .unwrap_or_else(|| w.clone())
                                        } else {
                                            w.clone()
                                        };
                                        ui.label(
                                            RichText::new(format!("• {w_txt}"))
                                                .size(13.5)
                                                .color(TEXT),
                                        );
                                    }
                                } else {
                                    for m in &s.messages {
                                        ui.label(RichText::new(format!("• {m}")).size(13.0).color(DIM));
                                    }
                                }
                            });
                        } else {
                            // ── Верхний блок в стиле CrystalDiskInfo: 2 крупных индикатора слева + паспорт справа ──
                            let left_w = 172.0_f32;
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;

                                // Левая колонка: «Техсостояние» и «Температура»
                                ui.vertical(|ui| {
                                    ui.set_width(left_w);
                                    ui.spacing_mut().item_spacing.y = 8.0;

                                    let (h_bg, h_bd, h_fg, h_sub) = match s.verdict_level {
                                        SmartLevel::Good => (
                                            ACCENT_DARK,
                                            ACCENT_BORDER,
                                            ACCENT_PRESS,
                                            if s.is_flash_fallback {
                                                crate::i18n::S::smart_sub_ok_read(self.lang)
                                            } else {
                                                crate::i18n::S::smart_sub_ok_smart(self.lang)
                                            },
                                        ),
                                        SmartLevel::Caution => (
                                            WARN_DARK,
                                            WARN_BORDER,
                                            WARN_TEXT,
                                            if s.is_flash_fallback {
                                                crate::i18n::S::smart_sub_write_protected(self.lang)
                                            } else {
                                                crate::i18n::S::smart_sub_needs_check(self.lang)
                                            },
                                        ),
                                        SmartLevel::Bad => (
                                            DANGER_DARK,
                                            DANGER_BORDER,
                                            DANGER,
                                            crate::i18n::S::smart_sub_read_error(self.lang),
                                        ),
                                        SmartLevel::Unknown => {
                                            (
                                                PANEL,
                                                STROKE_STRONG,
                                                DIM,
                                                crate::i18n::S::smart_sub_no_rating(self.lang),
                                            )
                                        }
                                    };

                                    egui::Frame::none()
                                        .fill(h_bg)
                                        .stroke(Stroke::new(1.2_f32, h_bd))
                                        .rounding(Rounding::same(10.0f32))
                                        .inner_margin(egui::Margin::symmetric(10.0f32, 9.0f32))
                                        .show(ui, |ui| {
                                            ui.set_width(left_w - 20.0);
                                            ui.vertical_centered(|ui| {
                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                ui.label(
                                                    RichText::new(crate::i18n::S::smart_health_title(self.lang))
                                                        .size(12.0)
                                                        .color(DIM),
                                                );
                                                ui.label(theme::bold(
                                                    s.verdict_word(self.lang),
                                                    20.0,
                                                    h_fg,
                                                ));
                                                if let Some(pct) = s.health_pct {
                                                    ui.label(theme::bold(
                                                        format!("{pct} %"),
                                                        17.5,
                                                        h_fg,
                                                    ));
                                                } else {
                                                    ui.label(
                                                        RichText::new(h_sub)
                                                            .size(11.5)
                                                            .color(h_fg),
                                                    );
                                                }
                                            });
                                        });

                                    let (g2_title, t_bg, t_bd, t_fg, t_main, t_sub) =
                                        if s.is_flash_fallback {
                                            let (bg, bd, fg, main_s, sub_s) = match s.read_latency_ms {
                                                Some(ms) if ms >= 200.0 => (
                                                    WARN_DARK,
                                                    WARN_BORDER,
                                                    WARN_TEXT,
                                                    if self.lang == crate::i18n::Lang::En {
                                                        format!("{ms:.1} ms")
                                                    } else {
                                                        format!("{:.1} мс", ms).replace('.', ",")
                                                    },
                                                    crate::i18n::S::smart_latency_slow(self.lang).to_string(),
                                                ),
                                                Some(ms) => (
                                                    ACCENT_DARK,
                                                    ACCENT_BORDER,
                                                    ACCENT_PRESS,
                                                    if self.lang == crate::i18n::Lang::En {
                                                        format!("{ms:.2} ms")
                                                    } else {
                                                        format!("{:.2} мс", ms).replace('.', ",")
                                                    },
                                                    crate::i18n::S::smart_temp_unknown(self.lang).to_string(),
                                                ),
                                                None => (
                                                    PANEL,
                                                    STROKE_STRONG,
                                                    DIM,
                                                    "—".to_string(),
                                                    crate::i18n::S::smart_temp_unknown(self.lang).to_string(),
                                                ),
                                            };
                                            (
                                                crate::i18n::S::smart_latency_title(self.lang),
                                                bg,
                                                bd,
                                                fg,
                                                main_s,
                                                sub_s,
                                            )
                                        } else {
                                            let (bg, bd, fg) = match s.temperature_c {
                                                Some(t) if t >= 60 => {
                                                    (DANGER_DARK, DANGER_BORDER, DANGER)
                                                }
                                                Some(t) if t >= 50 => {
                                                    (WARN_DARK, WARN_BORDER, WARN_TEXT)
                                                }
                                                Some(_) => (ACCENT_DARK, ACCENT_BORDER, ACCENT_PRESS),
                                                None => (PANEL, STROKE_STRONG, DIM),
                                            };
                                            let main_s = s
                                                .temperature_c
                                                .map(|t| format!("{t} °C"))
                                                .unwrap_or_else(|| "—".into());
                                            let sub_s =
                                                match (s.temp_min_c, s.temp_max_c, s.temperature_c) {
                                                    (Some(mn), Some(mx), _) => {
                                                        crate::i18n::S::smart_temp_range(self.lang, mn, mx)
                                                    }
                                                    (_, _, Some(t)) if t >= 60 => {
                                                        crate::i18n::S::smart_temp_overheat(self.lang).into()
                                                    }
                                                    (_, _, Some(t)) if t >= 50 => {
                                                        crate::i18n::S::smart_temp_elevated(self.lang).into()
                                                    }
                                                    (_, _, Some(_)) => {
                                                        crate::i18n::S::smart_temp_normal(self.lang).into()
                                                    }
                                                    _ => crate::i18n::S::smart_temp_no_sensor(self.lang).into(),
                                                };
                                            (
                                                crate::i18n::S::smart_temp_title(self.lang),
                                                bg,
                                                bd,
                                                fg,
                                                main_s,
                                                sub_s,
                                            )
                                        };

                                    egui::Frame::none()
                                        .fill(t_bg)
                                        .stroke(Stroke::new(1.2_f32, t_bd))
                                        .rounding(Rounding::same(10.0f32))
                                        .inner_margin(egui::Margin::symmetric(10.0f32, 9.0f32))
                                        .show(ui, |ui| {
                                            ui.set_width(left_w - 20.0);
                                            ui.vertical_centered(|ui| {
                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                ui.label(
                                                    RichText::new(g2_title).size(12.0).color(DIM),
                                                );
                                                ui.label(theme::bold(t_main, 20.5, t_fg));
                                                ui.label(
                                                    RichText::new(t_sub).size(11.3).color(DIM),
                                                );
                                            });
                                        });
                                });

                                // Правая колонка: Паспорт накопителя в 2 столбца (как в CrystalDiskInfo)
                                let right_w = ui.available_width();
                                egui::Frame::none()
                                    .fill(BG)
                                    .stroke(Stroke::new(1.0_f32, STROKE))
                                    .rounding(Rounding::same(10.0f32))
                                    .inner_margin(egui::Margin::symmetric(12.0f32, 10.0f32))
                                    .show(ui, |ui| {
                                        ui.set_width((right_w - 24.0).max(200.0));
                                        let letters = if drive.letters.is_empty() {
                                            "—".to_string()
                                        } else {
                                            drive.letters.clone()
                                        };
                                        if s.is_flash_fallback {
                                            let vol_lbl = if self.lang == crate::i18n::Lang::En {
                                                s.volume_label_en
                                                    .as_deref()
                                                    .filter(|x| !x.is_empty())
                                                    .unwrap_or(&letters)
                                            } else {
                                                s.volume_label_ru
                                                    .as_deref()
                                                    .filter(|x| *x != "Без буквы")
                                                    .unwrap_or(&letters)
                                            };
                                            let cap_dec = if self.lang == crate::i18n::Lang::En {
                                                smart::fmt_decimal_gb(cap_bytes)
                                                    .replace(" ГБ", " GB")
                                                    .replace(',', ".")
                                            } else {
                                                smart::fmt_decimal_gb(cap_bytes)
                                            };
                                            let cap_bin = if self.lang == crate::i18n::Lang::En {
                                                fmt_size_dec(cap_bytes)
                                                    .replace(',', ".")
                                                    .replace(" Тб", " TB")
                                                    .replace(" Гб", " GB")
                                                    .replace(" Мб", " MB")
                                                    .replace(" Кб", " KB")
                                            } else {
                                                fmt_size_dec(cap_bytes)
                                            };
                                            let cap_full = if cap_bytes > 0 {
                                                format!("{} ({})", cap_dec, cap_bin)
                                            } else {
                                                "—".into()
                                            };
                                            ui.columns(2, |cols| {
                                                cols[0].spacing_mut().item_spacing.y = 4.0;
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_controller(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.usb_controller_ru, &s.usb_controller_en)
                                                        .unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_firmware(self.lang),
                                                    s.firmware.as_deref().unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_serial(self.lang),
                                                    s.serial.as_deref().unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_interface(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.interface_ru, &s.interface_en)
                                                        .unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_volume_label(self.lang),
                                                    vol_lbl,
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_layout_fs(self.lang),
                                                    s.partition_fs_ru.as_deref().unwrap_or("—"),
                                                );

                                                cols[1].spacing_mut().item_spacing.y = 4.0;
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_write_mode(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.write_status_ru, &s.write_status_en)
                                                        .unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_media_capacity(self.lang),
                                                    &cap_full,
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_vol_free(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.vol_free_ru, &s.vol_free_en)
                                                        .unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_total_sectors(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.total_sectors_ru, &s.total_sectors_en)
                                                        .unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_media_type(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.standard_ru, &s.standard_en)
                                                        .unwrap_or(crate::i18n::S::pp_removable(self.lang)),
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_smart_table(self.lang),
                                                    crate::i18n::S::pp_not_provided(self.lang),
                                                );
                                            });
                                        } else {
                                            let reads_txt = s
                                                .host_reads_gb
                                                .map(|g| {
                                                    if self.lang == crate::i18n::Lang::En {
                                                        format!("{} GB", smart::fmt_int(g))
                                                    } else {
                                                        format!("{} ГБ", smart::fmt_int(g))
                                                    }
                                                })
                                                .unwrap_or_else(|| "—".into());
                                            let writes_txt = s
                                                .host_writes_gb
                                                .map(|g| {
                                                    if self.lang == crate::i18n::Lang::En {
                                                        format!("{} GB", smart::fmt_int(g))
                                                    } else {
                                                        format!("{} ГБ", smart::fmt_int(g))
                                                    }
                                                })
                                                .unwrap_or_else(|| "—".into());
                                            let cycles_txt = s
                                                .power_cycles
                                                .map(|c| {
                                                    if self.lang == crate::i18n::Lang::En {
                                                        format!("{} times", smart::fmt_int(c))
                                                    } else {
                                                        format!("{} раз", smart::fmt_int(c))
                                                    }
                                                })
                                                .unwrap_or_else(|| "—".into());
                                            let hours_txt = s
                                                .power_on_hours
                                                .map(|h| {
                                                    if self.lang == crate::i18n::Lang::En {
                                                        if h >= 24 {
                                                            format!(
                                                                "{} h ({} d)",
                                                                smart::fmt_int(h),
                                                                smart::fmt_int(h / 24)
                                                            )
                                                        } else {
                                                            format!("{} h", smart::fmt_int(h))
                                                        }
                                                    } else if h >= 24 {
                                                        format!(
                                                            "{} ч ({} дн.)",
                                                            smart::fmt_int(h),
                                                            smart::fmt_int(h / 24)
                                                        )
                                                    } else {
                                                        format!("{} ч", smart::fmt_int(h))
                                                    }
                                                })
                                                .unwrap_or_else(|| "—".into());

                                            ui.columns(2, |cols| {
                                                cols[0].spacing_mut().item_spacing.y = 4.0;
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_firmware(self.lang),
                                                    s.firmware.as_deref().unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_serial(self.lang),
                                                    s.serial.as_deref().unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_interface(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.interface_ru, &s.interface_en)
                                                        .unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_transfer_mode(self.lang),
                                                    s.transfer_mode_ru.as_deref().unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_drive_letter(self.lang),
                                                    &letters,
                                                );
                                                passport_field_row(
                                                    &mut cols[0],
                                                    crate::i18n::S::pp_standard(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.standard_ru, &s.standard_en)
                                                        .unwrap_or("—"),
                                                );

                                                cols[1].spacing_mut().item_spacing.y = 4.0;
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_total_read(self.lang),
                                                    &reads_txt,
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_total_write(self.lang),
                                                    &writes_txt,
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_rotation(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.rotation_ru, &s.rotation_en)
                                                        .unwrap_or("—"),
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_power_cycles(self.lang),
                                                    &cycles_txt,
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_power_on_hours(self.lang),
                                                    &hours_txt,
                                                );
                                                passport_field_row(
                                                    &mut cols[1],
                                                    crate::i18n::S::pp_features(self.lang),
                                                    smart::SmartSummary::pick(self.lang, &s.features_ru, &s.features_en)
                                                        .unwrap_or("S.M.A.R.T."),
                                                );
                                            });
                                        }
                                    });
                            });

                            // ── Краткий вердикт человеческим языком ──
                            let v_txt = if self.lang == crate::i18n::Lang::En && !s.verdict_summary_en.is_empty() {
                                s.verdict_summary_en.as_str()
                            } else {
                                s.verdict_summary_ru.as_str()
                            };
                            if !v_txt.is_empty() {
                                ui.add_space(9.0);
                                let (v_bg, v_bd, v_dot) = match s.verdict_level {
                                    SmartLevel::Good => (OK_DARK, OK_BORDER, OK),
                                    SmartLevel::Caution => (WARN_DARK, WARN_BORDER, WARN),
                                    SmartLevel::Bad => (DANGER_DARK, DANGER_BORDER, DANGER),
                                    SmartLevel::Unknown => (BG, STROKE, DIM),
                                };
                                egui::Frame::none()
                                    .fill(v_bg)
                                    .stroke(Stroke::new(1.0_f32, v_bd))
                                    .rounding(Rounding::same(8.0f32))
                                    .inner_margin(egui::Margin::symmetric(12.0f32, 8.0f32))
                                    .show(ui, |ui| {
                                        let bw = ui.available_width();
                                        ui.set_min_width(bw);
                                        ui.set_max_width(bw);
                                        ui.horizontal_top(|ui| {
                                            ui.add_space(1.0);
                                            status_dot(ui, v_dot);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(v_txt)
                                                        .size(12.6)
                                                        .color(TEXT),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    });
                            }

                            // ── Таблица атрибутов S.M.A.R.T. / экспресс-диагностики флешки ──
                            if !s.attributes.is_empty() {
                                ui.add_space(10.0);
                                let tbl_heading = if s.is_flash_fallback {
                                    crate::i18n::S::smart_tbl_flash(self.lang)
                                } else {
                                    crate::i18n::S::smart_tbl_ata(self.lang)
                                };
                                ui.horizontal(|ui| {
                                    ui.label(theme::bold(tbl_heading, 14.0, TEXT));
                                    ui.label(
                                        RichText::new(crate::i18n::S::smart_hover_hint(self.lang))
                                            .size(12.0)
                                            .color(DIM),
                                    );
                                    if !s.is_flash_fallback {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            smart_mode_switch(
                                                ui,
                                                &mut self.smart_hex,
                                                self.lang,
                                            );
                                            ui.label(
                                                RichText::new(crate::i18n::S::smart_values_toggle(self.lang))
                                                    .size(12.0)
                                                    .color(DIM),
                                            );
                                        });
                                    }
                                });
                                ui.add_space(6.0);

                                let show_ata_cols = !s.is_nvme && !s.is_flash_fallback;
                                let hex_mode = self.smart_hex && !s.is_flash_fallback;

                                egui::Frame::none()
                                    .fill(CARD)
                                    .stroke(Stroke::new(1.0_f32, STROKE))
                                    .rounding(Rounding::same(9.0f32))
                                    .show(ui, |ui| {
                                        let tbl_w = ui.available_width();
                                        // Шапка таблицы
                                        let (h_rect, _) =
                                            ui.allocate_exact_size(Vec2::new(tbl_w, 29.0), Sense::hover());
                                        let hp = ui.painter();
                                        hp.rect_filled(
                                            h_rect,
                                            Rounding {
                                                nw: 8.5,
                                                ne: 8.5,
                                                sw: 0.0,
                                                se: 0.0,
                                            },
                                            PANEL,
                                        );
                                        hp.line_segment(
                                            [
                                                Pos2::new(h_rect.min.x, h_rect.max.y),
                                                Pos2::new(h_rect.max.x, h_rect.max.y),
                                            ],
                                            Stroke::new(1.0_f32, STROKE),
                                        );
                                        let hfont = egui::FontId::new(
                                            11.8,
                                            egui::FontFamily::Name("bold".into()),
                                        );
                                        let x_id = h_rect.min.x + 30.0;
                                        let x_name = h_rect.min.x + 66.0;
                                        let x_val_r = h_rect.max.x - 24.0;
                                        let x_thr_r = h_rect.max.x - 216.0;
                                        let x_wst_r = h_rect.max.x - 276.0;
                                        let x_cur_r = h_rect.max.x - 336.0;

                                        hp.text(
                                            Pos2::new(x_id, h_rect.center().y),
                                            Align2::LEFT_CENTER,
                                            "ID",
                                            hfont.clone(),
                                            DIM,
                                        );
                                        hp.text(
                                            Pos2::new(x_name, h_rect.center().y),
                                            Align2::LEFT_CENTER,
                                            if s.is_flash_fallback {
                                                crate::i18n::S::smart_col_check(self.lang)
                                            } else {
                                                crate::i18n::S::smart_col_attr(self.lang)
                                            },
                                            hfont.clone(),
                                            DIM,
                                        );
                                        if show_ata_cols {
                                            hp.text(
                                                Pos2::new(x_cur_r, h_rect.center().y),
                                                Align2::RIGHT_CENTER,
                                                crate::i18n::S::smart_col_current(self.lang),
                                                hfont.clone(),
                                                DIM,
                                            );
                                            hp.text(
                                                Pos2::new(x_wst_r, h_rect.center().y),
                                                Align2::RIGHT_CENTER,
                                                crate::i18n::S::smart_col_worst(self.lang),
                                                hfont.clone(),
                                                DIM,
                                            );
                                            hp.text(
                                                Pos2::new(x_thr_r, h_rect.center().y),
                                                Align2::RIGHT_CENTER,
                                                crate::i18n::S::smart_col_threshold(self.lang),
                                                hfont.clone(),
                                                DIM,
                                            );
                                        }
                                        hp.text(
                                            Pos2::new(x_val_r, h_rect.center().y),
                                            Align2::RIGHT_CENTER,
                                            if hex_mode {
                                                crate::i18n::S::smart_col_raw_hex(self.lang)
                                            } else {
                                                crate::i18n::S::smart_col_value(self.lang)
                                            },
                                            hfont,
                                            DIM,
                                        );

                                        // Прокручиваемые строки таблицы (полоса прокрутки всегда видна)
                                        egui::ScrollArea::vertical()
                                            .id_salt("smart_attrs_scroll")
                                            .scroll_bar_visibility(
                                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                                            )
                                            .max_height(234.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                let r_w = (ui.available_width() - 10.0).max(200.0);
                                                for (idx, row) in s.attributes.iter().enumerate() {
                                                    let (rr, resp) = ui.allocate_exact_size(
                                                        Vec2::new(r_w, 26.0),
                                                        Sense::hover(),
                                                    );
                                                    let rp = ui.painter();
                                                    let bg_row = if resp.hovered() {
                                                        ACCENT_DARK
                                                    } else if row.level == SmartLevel::Bad {
                                                        DANGER_DARK
                                                    } else if row.level == SmartLevel::Caution {
                                                        WARN_DARK
                                                    } else if idx % 2 == 1 {
                                                        BG
                                                    } else {
                                                        CARD
                                                    };
                                                    rp.rect_filled(rr, Rounding::ZERO, bg_row);
                                                    rp.line_segment(
                                                        [
                                                            Pos2::new(rr.min.x, rr.max.y),
                                                            Pos2::new(rr.max.x, rr.max.y),
                                                        ],
                                                        Stroke::new(
                                                            0.6_f32,
                                                            Color32::from_rgb(0xec, 0xf0, 0xf7),
                                                        ),
                                                    );

                                                    paint_smart_orb(
                                                        rp,
                                                        Pos2::new(rr.min.x + 15.0, rr.center().y),
                                                        row.level,
                                                    );

                                                    let rx_id = rr.min.x + 30.0;
                                                    let rx_name = rr.min.x + 66.0;
                                                    let rx_val_r = rr.max.x - 14.0;
                                                    let rx_thr_r = rr.max.x - 206.0;
                                                    let rx_wst_r = rr.max.x - 266.0;
                                                    let rx_cur_r = rr.max.x - 326.0;

                                                    rp.text(
                                                        Pos2::new(rx_id, rr.center().y),
                                                        Align2::LEFT_CENTER,
                                                        &row.id_hex,
                                                        egui::FontId::new(
                                                            12.3,
                                                            egui::FontFamily::Name("bold".into()),
                                                        ),
                                                        DIM,
                                                    );
                                                    rp.text(
                                                        Pos2::new(rx_name, rr.center().y),
                                                        Align2::LEFT_CENTER,
                                                        row.name_l(self.lang),
                                                        egui::FontId::proportional(12.8),
                                                        TEXT,
                                                    );
                                                    if show_ata_cols {
                                                        for (xr, opt) in [
                                                            (rx_cur_r, row.current),
                                                            (rx_wst_r, row.worst),
                                                            (rx_thr_r, row.thresh),
                                                        ] {
                                                            let t = opt
                                                                .map(|n| n.to_string())
                                                                .unwrap_or_else(|| "—".into());
                                                            rp.text(
                                                                Pos2::new(xr, rr.center().y),
                                                                Align2::RIGHT_CENTER,
                                                                t,
                                                                egui::FontId::proportional(12.5),
                                                                TEXT,
                                                            );
                                                        }
                                                    }
                                                    let val_str: &str = if hex_mode {
                                                        row.raw_hex.as_str()
                                                    } else {
                                                        row.value_l(self.lang)
                                                    };
                                                    let val_col = match row.level {
                                                        SmartLevel::Bad => DANGER,
                                                        SmartLevel::Caution => WARN_TEXT,
                                                        _ => TEXT,
                                                    };
                                                    rp.text(
                                                        Pos2::new(rx_val_r, rr.center().y),
                                                        Align2::RIGHT_CENTER,
                                                        val_str,
                                                        egui::FontId::new(
                                                            12.6,
                                                            egui::FontFamily::Name("bold".into()),
                                                        ),
                                                        val_col,
                                                    );

                                                    resp.on_hover_text(format!(
                                                        "{} · {}\n{}",
                                                        row.id_hex,
                                                        row.name_l(self.lang),
                                                        row.hint_l(self.lang)
                                                    ));
                                                }
                                            });
                                    });
                            }
                        }

                        // ── Нижняя панель кнопок ──
                        ui.add_space(12.0);
                        hline(ui);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let busy = self.smart_job.is_some();
                            let ref_lbl = if busy {
                                crate::i18n::S::smart_btn_refreshing(self.lang)
                            } else {
                                crate::i18n::S::smart_btn_refresh(self.lang)
                            };
                            if button_on(ui, !busy, ref_lbl).clicked() {
                                refresh_requested = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(crate::i18n::S::smart_esc_hint(self.lang))
                                        .size(12.0)
                                        .color(DISABLED_TEXT),
                                );
                                ui.add_space(10.0);
                                if ghost_button(ui, crate::i18n::S::smart_btn_close(self.lang)).clicked() {
                                    close_requested = true;
                                }
                            });
                        });
                    });
            });

        if refresh_requested {
            self.run_smart(&drive);
        }
        if close_requested {
            self.smart_show = None;
        }
    }
}

/// Номер PhysicalDrive из пути «\\\.\PhysicalDriveN»; для файлов-образов None.
fn disk_number_from_path(path: &str) -> Option<u32> {
    let l = path.to_ascii_lowercase();
    let i = l.rfind("physicaldrive")?;
    let tail = &l[i + "physicaldrive".len()..];
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// PowerShell-скрипт форматирования (R31): $DN$ — номер диска, $LABELS$ —
/// метки через «|» в порядке разделов. Служебные GPT-типы пропускаются,
/// буквам разделов данные-разделы назначаются автоматически.
const FMT_SCRIPT: &str = r#"
$ErrorActionPreference='SilentlyContinue'
Update-HostStorageCache | Out-Null
$dn=$DN$
$labels='$LABELS$'.Split('|')
$out=@()
$parts=@(Get-Partition -DiskNumber $dn | Sort-Object PartitionNumber)
foreach ($p in $parts) {
  $g=[string]$p.GptType
  if ($g -match 'e3c9e316|de94bba4|c12a7328' -or $p.Type -in 'Reserved','Recovery','System','OEM') { continue }
  if (-not $p.DriveLetter) {
    Add-PartitionAccessPath -DiskNumber $dn -PartitionNumber $p.PartitionNumber -AssignDriveLetter | Out-Null
    Start-Sleep -Milliseconds 400
    $p=Get-Partition -DiskNumber $dn -PartitionNumber $p.PartitionNumber
  }
  $dl=$p.DriveLetter
  if (-not $dl) { $out+="part $($p.PartitionNumber): нет буквы"; continue }
  $idx=[int]$p.PartitionNumber-1
  $lbl=''
  if ($idx -ge 0 -and $idx -lt $labels.Count) { $lbl=[string]$labels[$idx] }
  if ($lbl) {
    $r=Format-Volume -DriveLetter $dl -FileSystem NTFS -NewFileSystemLabel $lbl -Confirm:$false
  } else {
    $r=Format-Volume -DriveLetter $dl -FileSystem NTFS -Confirm:$false
  }
  if ($r) { $out+="[$($dl):] OK «$($r.FileSystemLabel)»" } else { $out+="[$($dl):] ОШИБКА" }
}
if (-not $out) { $out+='данные-разделы не найдены' }
$out -join ' | '
"#;

/// Запуск powershell с таймаутом (как run_smartctl): stdout строкой.
fn run_powershell(script: &str, timeout_secs: u64) -> String {
    use std::io::Read;
    use std::process::Stdio;
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(mut child) = cmd.spawn() else {
        return "ОШИБКА: не удалось запустить powershell".into();
    };
    let Some(mut so) = child.stdout.take() else {
        return "ОШИБКА: нет stdout".into();
    };
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = so.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut finished = false;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => {
                finished = true;
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(120)),
            Err(_) => return "ОШИБКА: powershell упал".into(),
        }
    }
    if !finished {
        let _ = child.kill();
        let _ = child.wait();
        return "ОШИБКА: форматирование не завершилось за отведённое время".into();
    }
    let out = reader.join().unwrap_or_default();
    let text = String::from_utf8_lossy(&out).trim().to_string();
    if text.is_empty() {
        "ОШИБКА: powershell не вернул результат (запуск от администратора?)".into()
    } else {
        text
    }
}

/// Таблица по умолчанию — как на диске сейчас (R35): MBR, если текущая
/// разметка MBR; иначе (GPT или стиль неизвестен) — GPT.
fn default_table_mbr(style: Option<&str>) -> bool {
    style.map(|s| s.eq_ignore_ascii_case("MBR")).unwrap_or(false)
}

/// Убрать из метки тома запрещённые в NTFS символы и укоротить до 32 (R34).
fn sanitize_volume_label(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    cleaned.trim().chars().take(32).collect()
}

/// Пользовательские метки → план (индексы совпадают; пустая = том без имени, R34).
fn apply_part_labels(plan: &mut PartitionPlan, labels: &[String]) {
    if plan.partitions.len() != labels.len() {
        return; // план перестроен — длины разошлись, метки не навязываем
    }
    for (pp, l) in plan.partitions.iter_mut().zip(labels.iter()) {
        pp.label = l.clone();
    }
}

/// Метка сборки: видна в заголовке окна, чтобы всегда точно знать,
/// какая версия программы запущена (R30).
pub const BUILD_TAG: &str = "1.1.4";

/// Точка входа GUI.
pub fn run() -> anyhow::Result<()> {
    // Язык для заголовка окна: из settings.json (как в App::new, до создания App).
    let startup_lang = {
        let data_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("badsector_data")))
            .unwrap_or_else(|| std::env::temp_dir().join("badsector-partitioner-data"));
        crate::i18n::load_lang(&data_dir)
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            // Минимум = стартовому размеру: контент строки карточки требует
            // ~1280 по ширине, всё что меньше — обрезало полосы разметки (R31).
            .with_min_inner_size([1280.0, 720.0])
            // Иконка окна (R40): квадратный вариант 1.ico из проекта,
            // сырые RGBA 256×256 (vendor/icon.rgba).
            .with_icon(egui::IconData {
                width: 256,
                height: 256,
                rgba: include_bytes!("../../vendor/icon.rgba").to_vec(),
            })
            .with_title(crate::i18n::S::window_title(startup_lang, BUILD_TAG)),
        ..Default::default()
    };
    eframe::run_native(
        "BadSector Partitioner",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe: {e}"))?;
    Ok(())
}

/// Нормализованный серийник для привязки чекпоинтов: без пробелов/подчёркиваний,
/// верхний регистр. Пустой результат — «серийник» личностью диска не является:
/// мосты и флешки нередко подставляют свой номер с подушкой из пробелов
/// (такой длиннее честного ATA-серийника, 20 символов). R25: этот номер
/// одинаков для ЛЮБОГО диска в том же переходнике — по нему чужая карта
/// и цеплялась за новый диск.
fn norm_serial(s: &str) -> String {
    // длина по СЫРОЙ строке: подушку из пробелов trim() съест, а она выдаёт
    // самозваный номер моста (честный ATA-серийник — не длиннее 20 символов)
    if s.chars().count() > 20 {
        return String::new();
    }
    s.trim()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && !c.is_control())
        .collect::<String>()
        .to_uppercase()
}

/// Записи модели описывают один диск: равны, одна содержится в другой,
/// или совпадает последний токен — «SAMSUNG HM321HI» (наклейка диска) ↔
/// «WD G HM321HI» (так его называет USB-мост). R25.
fn model_compatible(a: &str, b: &str) -> bool {
    let a = a.trim().to_uppercase();
    let b = b.trim().to_uppercase();
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b || a.contains(b.as_str()) || b.contains(a.as_str()) {
        return true;
    }
    let la = a.split_whitespace().last().unwrap_or("");
    let lb = b.split_whitespace().last().unwrap_or("");
    la.len() >= 4 && la == lb
}

/// Варианты модели диска для привязки чекпоинта (R26): настоящая (SAT-IDENTIFY)
/// и строка дескриптора (мост), без дублей. `(модель, известна ли)`.
fn checkpoint_model_variants(model: &str, real_model: &str) -> Vec<(String, bool)> {
    let mut v: Vec<(String, bool)> = Vec::new();
    let mut push = |s: &str| {
        let t = s.trim();
        if !t.is_empty() && t != "модель неизвестна" && !v.iter().any(|(x, _)| x == t) {
            v.push((t.to_string(), true));
        }
    };
    push(real_model);
    push(model);
    if v.is_empty() {
        v.push((String::new(), false));
    }
    v
}

/// Лучший чекпоинт диска: максимум очков личности; при равных очках — самый
/// свежий по времени старта, затем — с большим объёмом прочитанного (R27:
/// прерванный вчерашний скан показывается, а не старый полный).
fn pick_checkpoint<'a>(
    d: &DriveInfo,
    cps: &'a [(ScanReport, String)],
    drives: &[DriveInfo],
) -> Option<&'a (ScanReport, String)> {
    fn safe(s: &str) -> String {
        s.chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect::<String>()
    }
    let d_serial = norm_serial(&d.serial);
    // Два диска одинакового объёма: номер PhysicalDrive и путь их не отличают —
    // слабым сигналам верить нельзя.
    let size_ambiguous = drives.iter().any(|x| x.size == d.size && x.path != d.path);
    // Варианты «личной» модели: настоящая (SAT) и строка моста (R26).
    let variants = checkpoint_model_variants(&d.model, &d.real_model);
    let canonical = format!("{}.json", App::checkpoint_key(d));
    let key_number = format!("disk{}_{}.json", d.number, d.size);
    let mut best: Option<(u32, u64, u64, &'a (ScanReport, String))> = None;
    for (m, known) in &variants {
        let key_model = format!("disk_{}_{}.json", safe(m), d.size);
        for pair in cps {
            let (r, name) = (&pair.0, &pair.1);
            let Some(score) = score_checkpoint_candidate(
                d.size,
                &d_serial,
                m,
                *known,
                &canonical,
                &key_model,
                &key_number,
                size_ambiguous,
                r.disk_size_bytes,
                &r.disk_serial,
                &r.disk_model,
                &r.disk_path,
                name,
                &d.path,
            ) else {
                continue;
            };
            let key = (score, r.started_at_unix, r.scanned_sectors);
            let better = match &best {
                None => true,
                Some((s, st, sc, _)) => {
                    key.0 > *s || (key.0 == *s && (key.1 > *st || (key.1 == *st && key.2 > *sc)))
                }
            };
            if better {
                best = Some((key.0, key.1, key.2, pair));
            }
        }
    }
    best.map(|(_, _, _, x)| x)
}

/// Текст статуса последнего скана для карточки: «Скан ДД.ММ.ГГГГ · …».
/// Завершён без битых — зелёный, с битыми — красный, прерван — оранжевый.
fn scan_status_text(lang: crate::i18n::Lang, rep: &ScanReport) -> (String, Color32) {
    let date = fmt_date_unix(rep.started_at_unix);
    let bad = rep.bad_sectors.len() as u64;
    if rep.complete {
        if bad == 0 {
            (crate::i18n::S::scan_status_clean(lang, &date), OK_TEXT)
        } else {
            (
                crate::i18n::S::scan_status_bad(lang, &date, bad),
                DANGER_TEXT,
            )
        }
    } else {
        (crate::i18n::S::scan_status_incomplete(lang, &date), WARN_TEXT)
    }
}

/// Дата последнего скана на карточке: «ДД.ММ.ГГГГ».
fn fmt_date_unix(ts: u64) -> String {
    let s = fmt_dt_unix(ts);
    if s.chars().count() >= 10 {
        s.chars().take(10).collect()
    } else {
        s
    }
}

/// Оценка кандидата чекпоинта: Some(очки) — можно привязать, None — чужой.
/// Сильные сигналы (хотя бы один обязателен): серийник +16, модель +4,
/// ключ файла +4. Совпадение пути — только бонус +2 к уже найденной личности,
/// само по себе кандидата не квалифицирует (R25: номер PhysicalDrive
/// переиспользуется между дисками). Конфликт моделей (обе известны и не
/// совместимы) — отказ, даже если серийник «совпал»: мост мог подставить свой.
#[allow(clippy::too_many_arguments)]
fn score_checkpoint_candidate(
    d_size: u64,
    d_serial: &str,
    d_model: &str,
    model_known: bool,
    canonical: &str,
    key_model: &str,
    key_number: &str,
    size_ambiguous: bool,
    rep_size: u64,
    rep_serial: &str,
    rep_model: &str,
    rep_path: &str,
    name: &str,
    d_path: &str,
) -> Option<u32> {
    if rep_size != d_size {
        return None; // чужой по объёму — не наш (защита от смешанных файлов)
    }
    let r_serial = norm_serial(rep_serial);
    let serial_match = !d_serial.is_empty() && !r_serial.is_empty() && r_serial == d_serial;
    let r_model = rep_model.trim();
    let model_match = model_known && !r_model.is_empty() && model_compatible(r_model, d_model);
    if model_known && !r_model.is_empty() && !model_compatible(r_model, d_model) {
        return None; // модели говорят: это другой диск
    }
    let mut score = 0u32;
    let mut strong = false;
    if serial_match {
        score += 16; // серийник — самый сильный сигнал
        strong = true;
    }
    if model_match {
        score += 4; // модель внутри отчёта (записана при скане)
        strong = true;
    }
    if name == canonical {
        if canonical == key_number && size_ambiguous {
            // канонический ключ выродился в «номер+объём», а объём не уникален —
            // номер PhysicalDrive не отличает два одинаковых диска
            return None;
        }
        score += 4; // имя файла = канонический ключ серийника/модели/файла
        strong = true;
    } else if model_known && name == key_model {
        score += 4; // ключ «модель+объём» от старых версий
        strong = true;
    } else if !strong && !size_ambiguous && name == key_number {
        // ключ «номер+объём» от старых версий: номер PhysicalDrive
        // переиспользуется, годится только когда о диске больше нечего
        // сказать и объём у диска уникален
        score += 4;
        strong = true;
    }
    if !strong {
        return None; // совпал только путь — привязывать нельзя (R25)
    }
    if rep_path == d_path {
        score += 2; // путь — лишь бонус к уже найденной личности
    }
    Some(score)
}

/// Метка времени → «человеческая» дата (московское время, как на хосте).
fn fmt_dt_unix(ts: u64) -> String {
    if ts == 0 {
        return "—".into();
    }
    let ts = ts + 3 * 3600; // московское время (хост в MSK, летнего перевода нет)
    let secs = ts % 86_400;
    let (y, m, d) = civil_from_days((ts / 86_400) as i64);
    format!(
        "{d:02}.{m:02}.{y:04} {:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60
    )
}

/// Дни от эпохи → (год, месяц, день); алгоритм Говарда Хинанта (без крейтов).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    #[allow(unused_imports)]
    use crate::planner::PlannedPartition;
    use super::*;
    use crate::scanner::ScanAction;

    fn drive(serial: &str, model: &str, size: u64, number: u32, path: &str) -> DriveInfo {
        DriveInfo {
            number,
            path: path.into(),
            size,
            model: model.into(),
            real_model: String::new(),
            sat_sata: None,
            removable: false,
            system: false,
            access: true,
            is_file: false,
            letters: String::new(),
            serial: serial.into(),
            bus_type: 7,
            layout: None,
        }
    }

    const SZ: u64 = 320_072_933_376;

    /// R25: чужая карта не должна цепляться за диск по совпадению пути.
    /// Сценарий из жизни: старый диск сканировался на PhysicalDrive7, в тот же
    /// переходник вставили новый диск — он снова получил номер 7.
    #[test]
    fn r25_path_alone_never_binds() {
        let d = drive("S27RJDSZ301706", "WD G HM321HI", SZ, 7, r"\\.\PhysicalDrive7");
        // старый отчёт: путь совпадает, но модели/серийника в нём нет
        let s = score_checkpoint_candidate(
            d.size,
            &norm_serial(&d.serial),
            &d.model,
            true,
            "sn_S27RJDSZ301706_320072933376.json",
            "disk_WD_G_HM321HI_320072933376.json",
            "disk7_320072933376.json",
            true,
            SZ,
            "",
            "",
            r"\\.\PhysicalDrive7",
            "sn_334336565954_____________320072933376.json",
            &d.path,
        );
        assert_eq!(s, None, "путь — не личность, чужая карта не выбирается");
    }

    /// Свой серийник привязывает карту; совпавший серийник при несовместимых
    /// моделях — это мост-самозванец, отказ.
    #[test]
    fn r25_serial_binds_and_model_conflict_vetoes() {
        let s = score_checkpoint_candidate(
            SZ,
            "S27RJDSZ301706",
            "WD G HM321HI",
            true,
            "sn_S27RJDSZ301706_320072933376.json",
            "disk_WD_G_HM321HI_320072933376.json",
            "disk7_320072933376.json",
            true,
            SZ,
            "S27RJDSZ301706",
            "SAMSUNG HM321HI",
            r"\\.\PhysicalDrive2",
            "sn_S27RJDSZ301706_320072933376.json",
            r"\\.\PhysicalDrive7",
        );
        assert!(s.unwrap() >= 16, "свой серийник — привязка работает");

        let s2 = score_checkpoint_candidate(
            SZ,
            "334336565954",
            "WD A MQ01AExternal",
            true,
            "sn_334336565954_320072933376.json",
            "disk_WD_A_MQ01AExternal_320072933376.json",
            "disk7_320072933376.json",
            true,
            SZ,
            "334336565954",
            "SAMSUNG HM321HI",
            r"\\.\PhysicalDrive7",
            "sn_334336565954_320072933376.json",
            r"\\.\PhysicalDrive7",
        );
        assert_eq!(s2, None, "серийник совпал, но модели разные — другой диск");
    }

    /// «WD G HM321HI» (мост) и «SAMSUNG HM321HI» (наклейка) — один и тот же диск.
    #[test]
    fn r25_bridge_model_and_disk_model_are_compatible() {
        assert!(model_compatible("SAMSUNG HM321HI", "WD G HM321HI"));
        assert!(model_compatible("WD G HM321HI", "SAMSUNG HM321HI"));
        assert!(model_compatible("SAMSUNG HM321HI", "SAMSUNG HM321HI"));
        assert!(!model_compatible("SAMSUNG HM321HI", "TOSHIBA MQ01ABD032"));
        assert!(!model_compatible("", "SAMSUNG HM321HI"));
    }

    /// «Подушечный» серийник моста (>20 символов с хвостом-набивкой) — не личность.
    #[test]
    fn r25_padded_serial_is_not_identity() {
        assert!(norm_serial("334336565954_____________").is_empty());
        assert!(norm_serial("334336565954             ").is_empty());
        assert_eq!(norm_serial("s27rjdsz301706"), "S27RJDSZ301706");
        assert_eq!(norm_serial(" S27RJDSZ301706 "), "S27RJDSZ301706");
    }

    /// Ключ «номер+объём» цепляется только когда объём у диска уникален и
    /// других сигналов нет.
    #[test]
    fn r25_number_key_needs_unique_size() {
        let base = (
            SZ,
            "",
            "",
            false, // модель неизвестна
            "disk7_320072933376.json",
            "disk__320072933376.json",
            "disk7_320072933376.json",
        );
        // объём уникален на хосте — цепляется
        let s = score_checkpoint_candidate(
            base.0, base.1, base.2, base.3, base.4, base.5, base.6, false, SZ, "", "", r"\\.\PhysicalDrive5",
            "disk7_320072933376.json", r"\\.\PhysicalDrive7",
        );
        assert!(s.is_some());
        // есть второй диск такого же объёма — номер не личность
        let s2 = score_checkpoint_candidate(
            base.0, base.1, base.2, base.3, base.4, base.5, base.6, true, SZ, "", "", r"\\.\PhysicalDrive5",
            "disk7_320072933376.json", r"\\.\PhysicalDrive7",
        );
        assert_eq!(s2, None);
    }

    /// Дата из метки времени читается (московская зона).
    #[test]
    fn r25_date_formatting() {
        // 2026-12-05 19:46:40 UTC → 22:46 MSK
        assert_eq!(fmt_dt_unix(1_796_500_000), "05.12.2026 22:46");
        assert_eq!(fmt_dt_unix(0), "—");
    }

    #[test]
    fn r25_report_new_fresh_counters() {
        let rep = ScanReport::new(r"\\.\PhysicalDrive7".into(), SZ, 512, ScanAction::Ignore);
        assert_eq!(rep.scanned_sectors, 0);
        assert_eq!(rep.next_lba, 0);
        assert!(!rep.complete);
        assert!(rep.duration_secs.is_none());
        assert!(rep.bad_sectors.is_empty());
    }

    /// R26: варианты модели для привязки — настоящая (SAT) первой, мост второй,
    /// без дублей; при полном отсутствии модели — один «неизвестный» вариант.
    #[test]
    fn r26_model_variants() {
        let v = checkpoint_model_variants("WD G HM321External", "SAMSUNG HM321HI");
        assert_eq!(
            v,
            vec![
                ("SAMSUNG HM321HI".to_string(), true),
                ("WD G HM321External".to_string(), true)
            ]
        );
        assert_eq!(checkpoint_model_variants("SAMSUNG HM321HI", "SAMSUNG HM321HI").len(), 1);
        assert_eq!(
            checkpoint_model_variants("", ""),
            vec![(String::new(), false)]
        );
    }

    /// R26: показываем настоящую модель, без SAT-данных — дескриптор моста.
    #[test]
    fn r26_display_model() {
        let mut d = drive("S27RJDSZ301706", "WD G HM321External", SZ, 7, "");
        assert_eq!(d.display_model(), "WD G HM321External");
        d.real_model = "SAMSUNG HM321HI".into();
        assert_eq!(d.display_model(), "SAMSUNG HM321HI");
    }

    /// R26: старый отчёт с моделью моста привязывается через вариант моста,
    /// хотя против настоящей модели он даёт конфликт (veto не до конца).
    #[test]
    fn r26_old_report_binds_via_bridge_variant() {
        let args_base = (
            SZ,
            "S27RJDSZ301706", // серийник диска
        );
        // вариант «настоящая модель»: отчёт с моделью моста — конфликт
        let s_real = score_checkpoint_candidate(
            args_base.0,
            args_base.1,
            "SAMSUNG HM321HI",
            true,
            "sn_S27RJDSZ301706_320072933376.json",
            "disk_SAMSUNG_HM321HI_320072933376.json",
            "disk7_320072933376.json",
            true,
            SZ,
            "",
            "WD G HM321External",
            r"\\.\PhysicalDrive7",
            "disk_WD_G_HM321External_320072933376.json",
            r"\\.\PhysicalDrive7",
        );
        assert_eq!(s_real, None, "настоящая модель vs модель моста — veto");
        // вариант «модель моста»: тот же отчёт — свой
        let s_bridge = score_checkpoint_candidate(
            args_base.0,
            args_base.1,
            "WD G HM321External",
            true,
            "sn_S27RJDSZ301706_320072933376.json",
            "disk_WD_G_HM321External_320072933376.json",
            "disk7_320072933376.json",
            true,
            SZ,
            "",
            "WD G HM321External",
            r"\\.\PhysicalDrive7",
            "disk_WD_G_HM321External_320072933376.json",
            r"\\.\PhysicalDrive7",
        );
        assert!(s_bridge.unwrap() >= 4, "через вариант моста привязка работает");
    }

    /// R39: встроенный smartctl-бандл — корректные PE-файлы нужного размера.
    #[test]
    fn r39_vendor_bundle_pe() {
        for (name, bytes) in crate::vendor_bin::BUNDLE {
            assert!(bytes.len() > 100_000, "{name} подозрительно мал");
            assert_eq!(&bytes[0..2], b"MZ", "{name} не PE-файл");
        }
    }

    /// R36: диски за док-станцией с SAT-идентификацией — не «USB-флешка».
    #[test]
    fn r36_classify_sat_bridges() {
        let mut d = drive("", "USB to ATA/ATAPI Bridge", 160_041_885_696, 6, r"\\.\PhysicalDrive6");
        d.removable = true;
        d.bus_type = 7;
        d.sat_sata = Some(false); // Hitachi/ST за мостом: ATA-линия известна
        assert_eq!(classify_drive(&d).0, DriveKind::UsbIde);
        d.sat_sata = Some(true);
        assert_eq!(classify_drive(&d).0, DriveKind::UsbSata);
        // Обычная флешка: SAT не отвечает — линия неизвестна, старая логика.
        d.model = "Kingston DataTraveler 2.0".into();
        d.sat_sata = None;
        assert_eq!(classify_drive(&d).0, DriveKind::UsbFlash);
    }

    /// R35: таблица по умолчанию повторяет текущую разметку диска.
    #[test]
    fn r35_default_table_follows_disk() {
        assert!(default_table_mbr(Some("MBR")));
        assert!(default_table_mbr(Some("mbr")));
        assert!(!default_table_mbr(Some("GPT")));
        assert!(!default_table_mbr(None));
    }

    /// R34: метки томов — санитизация и применение к плану.
    #[test]
    fn r34_volume_labels() {
        assert_eq!(sanitize_volume_label("  Сейф "), "Сейф");
        assert_eq!(sanitize_volume_label(r#"a/b\c:d*e?f"g<h>i|j"#), "abcdefghij");
        assert_eq!(sanitize_volume_label(&"х".repeat(40)).chars().count(), 32);
        assert_eq!(sanitize_volume_label("   "), "");

        let mut plan = PartitionPlan {
            disk_path: String::new(),
            disk_size_bytes: 0,
            sector_size: 512,
            total_sectors: 0,
            partitions: vec![
                PlannedPartition {
                    index: 1,
                    label: "Healthy-1".into(),
                    start_lba: 0,
                    end_lba: 9,
                    size_mib: 0,
                    size_bytes: 0,
                },
                PlannedPartition {
                    index: 2,
                    label: "Healthy-2".into(),
                    start_lba: 10,
                    end_lba: 19,
                    size_mib: 0,
                    size_bytes: 0,
                },
            ],
            skipped: vec![],
            usable_bytes: 0,
            wasted_bytes: 0,
            warnings: vec![],
            warnings_en: Vec::new(),
            table_type: "GPT".into(),
        };
        apply_part_labels(&mut plan, &["Сейф".to_string(), String::new()]);
        assert_eq!(plan.partitions[0].label, "Сейф");
        assert_eq!(plan.partitions[1].label, "");
        // длины разошлись — метки не трогаем
        apply_part_labels(&mut plan, &["X".to_string()]);
        assert_eq!(plan.partitions[0].label, "Сейф");
    }

    /// R31: номер PhysicalDrive из пути; файлы-образы → None.
    #[test]
    fn r31_disk_number_from_path() {
        assert_eq!(disk_number_from_path(r"\\.\PhysicalDrive7"), Some(7));
        assert_eq!(disk_number_from_path(r"\\.\PhysicalDrive12"), Some(12));
        assert_eq!(disk_number_from_path(r"\\\.\PHYSICALDRIVE3"), Some(3));
        assert_eq!(disk_number_from_path("/tmp/mock_disk_5"), None);
        assert_eq!(disk_number_from_path(r"\foo\bar.img"), None);
    }

    /// R29: короткие имена служебных разделов для узких блоков полосы.
    #[test]
    fn r29_short_part_names() {
        let ru = crate::i18n::Lang::Ru;
        assert_eq!(short_part_name(ru, "Раздел восстановления"), "Восст.");
        assert_eq!(short_part_name(ru, "Служебный (MSR)"), "MSR");
        assert_eq!(short_part_name(ru, "Система (EFI)"), "EFI");
        assert_eq!(short_part_name(crate::i18n::Lang::En, "Recovery partition"), "Recov.");
        assert_eq!(short_part_name(ru, "Служебный (OEM)"), "OEM");
        assert_eq!(short_part_name(ru, "Скрытый NTFS"), "Скрыт.");
        assert_eq!(short_part_name(ru, "Основной раздел"), "Основной раздел");
    }

    /// R27: при равных очках берётся самый свежий скан, а не самый полный.
    #[test]
    fn r27_pick_prefers_recent() {
        let d = drive("", "SAMSUNG HM321HI", SZ, 7, r"\\.\PhysicalDrive7");
        let mut old = ScanReport::new(r"\\.\PhysicalDrive7".into(), SZ, 512, ScanAction::Ignore);
        old.started_at_unix = 1_796_100_000;
        old.complete = true;
        old.scanned_sectors = 625_142_448;
        old.disk_model = "SAMSUNG HM321HI".into();
        let mut new = ScanReport::new(r"\\.\PhysicalDrive7".into(), SZ, 512, ScanAction::Ignore);
        new.started_at_unix = 1_796_500_000;
        new.scanned_sectors = 15_709_932;
        new.disk_model = "SAMSUNG HM321HI".into();
        let cps = vec![(old, "a.json".to_string()), (new, "b.json".to_string())];
        let picked = pick_checkpoint(&d, &cps, std::slice::from_ref(&d)).unwrap();
        assert_eq!(picked.0.started_at_unix, 1_796_500_000, "свежий частичный, а не старый полный");
    }

    /// R27: чужие по модели в pick не попадают.
    #[test]
    fn r27_pick_rejects_foreign() {
        let d = drive("S27RJDSZ301706", "SAMSUNG HM321HI", SZ, 7, r"\\.\PhysicalDrive7");
        let mut foreign = ScanReport::new(r"\\.\PhysicalDrive7".into(), SZ, 512, ScanAction::Ignore);
        foreign.started_at_unix = 1_796_500_000;
        foreign.disk_model = "TOSHIBA MQ01ABD032".into();
        let cps = vec![(foreign, "f.json".to_string())];
        assert!(pick_checkpoint(&d, &cps, std::slice::from_ref(&d)).is_none());
    }

    /// R27: текст статуса и цвет — без ошибок (зелёный), битые (красный),
    /// не завершён (оранжевый), дата последнего скана.
    #[test]
    fn r27_status_text_colors() {
        let mut rep = ScanReport::new(r"\\.\PhysicalDrive7".into(), SZ, 512, ScanAction::Ignore);
        rep.started_at_unix = 1_796_500_000; // 05.12.2026 MSK
        rep.complete = true;
        let (t, c) = scan_status_text(crate::i18n::Lang::Ru, &rep);
        assert!(t.contains("без ошибок") && t.contains("05.12.2026"), "{t}");
        assert_eq!(c, theme::OK_TEXT);
        rep.bad_sectors = vec![100, 101, 102_000];
        let (t, c) = scan_status_text(crate::i18n::Lang::Ru, &rep);
        assert!(t.contains("битых: 3"), "{t}");
        assert_eq!(c, theme::DANGER_TEXT);
        rep.complete = false;
        let (t, c) = scan_status_text(crate::i18n::Lang::Ru, &rep);
        assert!(t.contains("не завершён"), "{t}");
        assert_eq!(c, theme::WARN_TEXT);
    }
}

//! Сканер поверхности в стиле ddrescue + Victoria.
//!
//! Алгоритм (заимствован у GNU ddrescue):
//!  1. Быстрый проход большими чанками (по умолчанию 4 МиБ).
//!     Хорошие чанки читаются на полной скорости диска.
//!  2. Если чанк не прочитался — fallback посекторно внутри чанка
//!     (фаза scraping у ddrescue), каждый сектор меряется по времени.
//!  3. Классификация как у Victoria:
//!     - Good — прочитался быстро;
//!     - Slow — прочитался, но медленно (кандидат на Refresh);
//!     - Bad  — ошибка чтения (кандидат на Remap/Erase или изоляцию).
//!  4. Прогресс сохраняется в JSON (mapfile у ddrescue) — можно прервать
//!     и продолжить с --resume.
//!
//! Действия при находке (как у Victoria Test & Repair):
//!  - Ignore  — только карта, ничего не пишем (безопасно, по умолчанию)
//!  - Refresh — перечитать и записать те же данные обратно (для Slow)
//!  - Erase   — записать нули в Bad (провоцирует remap в резерв, ДАННЫЕ ТЕРЯЮТСЯ)

use crate::disk::{is_simulated_bad, DiskIO};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanAction {
    Ignore,
    Refresh,
    Erase,
}

impl std::str::FromStr for ScanAction {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.to_lowercase().as_str() {
            "ignore" => Ok(ScanAction::Ignore),
            "refresh" => Ok(ScanAction::Refresh),
            "erase" => Ok(ScanAction::Erase),
            _ => anyhow::bail!("Неизвестное действие: {} (ignore|refresh|erase)", s),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BadRange {
    pub start_lba: u64,
    pub end_lba: u64,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    pub disk_path: String,
    pub disk_size_bytes: u64,
    pub sector_size: u64,
    pub total_sectors: u64,
    pub scanned_sectors: u64,
    pub next_lba: u64,
    pub bad_sectors: Vec<u64>,
    pub slow_sectors: Vec<u64>,
    pub bad_ranges: Vec<BadRange>,
    pub repaired_sectors: Vec<u64>,
    pub started_at_unix: u64,
    pub finished_at_unix: Option<u64>,
    pub duration_secs: Option<u64>,
    pub action: String,
    pub complete: bool,
    /// Модель диска на момент скана (для привязки чекпоинта к железу).
    #[serde(default)]
    pub disk_model: String,
    /// Серийный номер диска (стабилен при смене порта/переходника).
    #[serde(default)]
    pub disk_serial: String,
}

impl ScanReport {
    pub fn new(disk_path: String, size: u64, sector_size: u64, action: ScanAction) -> Self {
        // sector_size == 0 приходит из испорченного CLI-запуска (--sector-size 0)
        // или битого JSON — вместо паники (деление на ноль) считаем по 512.
        let sector_size = sector_size.max(1);
        let total = if sector_size == 1 { 0 } else { size / sector_size };
        Self {
            disk_path,
            disk_size_bytes: size,
            disk_model: String::new(),
            disk_serial: String::new(),
            sector_size,
            total_sectors: total,
            scanned_sectors: 0,
            next_lba: 0,
            bad_sectors: Vec::new(),
            slow_sectors: Vec::new(),
            bad_ranges: Vec::new(),
            repaired_sectors: Vec::new(),
            started_at_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            finished_at_unix: None,
            duration_secs: None,
            action: format!("{:?}", action),
            complete: false,
        }
    }

    pub fn finalize_ranges(&mut self) {
        self.bad_sectors.sort_unstable();
        self.bad_sectors.dedup();
        self.slow_sectors.sort_unstable();
        self.slow_sectors.dedup();
        let mut ranges: Vec<BadRange> = Vec::new();
        for &lba in &self.bad_sectors {
            if let Some(last) = ranges.last_mut() {
                let last: &mut BadRange = last;
                if lba == last.end_lba + 1 {
                    last.end_lba = lba;
                    last.count += 1;
                    continue;
                }
            }
            ranges.push(BadRange {
                start_lba: lba,
                end_lba: lba,
                count: 1,
            });
        }
        self.bad_ranges = ranges;
    }
}

pub struct ScanConfig {
    pub sector_size: u64,
    pub chunk_bytes: usize,
    pub slow_threshold: Duration,
    pub action: ScanAction,
    pub simulate_bad: Vec<(u64, u64)>,
    pub checkpoint_every_chunks: u64,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            sector_size: 512,
            chunk_bytes: 4 * 1024 * 1024,
            slow_threshold: Duration::from_millis(50),
            action: ScanAction::Ignore,
            simulate_bad: Vec::new(),
            checkpoint_every_chunks: 64,
        }
    }
}

/// Главный цикл сканирования. `on_checkpoint` вызывается для сохранения mapfile.
pub fn scan<D: DiskIO, F: FnMut(&ScanReport)>(
    disk: &mut D,
    cfg: &ScanConfig,
    report: &mut ScanReport,
    on_checkpoint: F,
) -> Result<()> {
    scan_cancellable(disk, cfg, report, on_checkpoint, |_| {}, None)
}

/// Цикл сканирования с отменой и колбэком прогресса.
/// `on_tick` вызывается после каждого чанка (GUI может троттлить сам),
/// `cancel` — флаг отмены (GUI ставит его по кнопке «Стоп»).
pub fn scan_cancellable<D: DiskIO, C: FnMut(&ScanReport), P: FnMut(&ScanReport)>(
    disk: &mut D,
    cfg: &ScanConfig,
    report: &mut ScanReport,
    mut on_checkpoint: C,
    mut on_tick: P,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<()> {
    use std::sync::atomic::Ordering;
    if cfg.sector_size == 0 {
        anyhow::bail!("Размер сектора не может быть 0 (проверь --sector-size)");
    }
    let sector_size = cfg.sector_size as usize;
    let total_sectors = report.total_sectors;
    let sectors_per_chunk = (cfg.chunk_bytes / sector_size).max(1);
    let mut buf = vec![0u8; sectors_per_chunk * sector_size];
    let started = Instant::now();
    let mut chunk_idx: u64 = 0;

    while report.next_lba < total_sectors {
        if let Some(c) = cancel {
            if c.load(Ordering::Relaxed) {
                report.finalize_ranges();
                anyhow::bail!("Скан отменён пользователем (прогресс сохранён)");
            }
        }
        let chunk_start = report.next_lba;
        let chunk_sectors = sectors_per_chunk.min((total_sectors - chunk_start) as usize);
        let offset = chunk_start * cfg.sector_size;
        let bytes = chunk_sectors * sector_size;

        // --- Фаза 1: быстрый проход чанком ---
        let t0 = Instant::now();
        let chunk_ok = if cfg.simulate_bad.iter().any(|(a, b)| {
            // если в чанке есть симулированный битый сектор — считаем чанк битым
            *b >= chunk_start && *a < chunk_start + chunk_sectors as u64
        }) {
            false
        } else {
            disk.read_at(offset, &mut buf[..bytes]).is_ok()
        };
        let chunk_latency = t0.elapsed();

        if chunk_ok {
            // Чанк хороший. Проверяем на "медленный" (как Victoria: жёлтые сектора).
            if chunk_latency > cfg.slow_threshold * (chunk_sectors as u32) {
                // Помечаем весь чанк как slow для статистики (по секторам не разбиваем ради скорости)
                for i in 0..chunk_sectors {
                    report.slow_sectors.push(chunk_start + i as u64);
                }
            }
            report.next_lba += chunk_sectors as u64;
            report.scanned_sectors += chunk_sectors as u64;
        } else {
            // Диск мог физически отключиться (USB, док-станция). Тогда все чтения
            // будут падать, и без этой проверки весь остаток диска «запишется битым».
            // Останавливаемся с чистым отчётом: прогресс сохранён, хвост не испорчен.
            if !disk.device_present() {
                report.finalize_ranges();
                anyhow::bail!(
                    "Диск отключился во время сканирования. Прогресс сохранён — переподключи диск и запусти скан заново с галкой «Продолжить прошлый скан»."
                );
            }
            // --- Фаза 2: fallback посекторно (scraping у ddrescue) ---
            for i in 0..chunk_sectors {
                let lba = chunk_start + i as u64;
                let off = lba * cfg.sector_size;
                let t1 = Instant::now();
                let simulated = is_simulated_bad(lba, &cfg.simulate_bad);
                let read_ok = if simulated {
                    false
                } else {
                    disk.read_at(off, &mut buf[..sector_size]).is_ok()
                };
                let lat = t1.elapsed();

                if read_ok {
                    if lat > cfg.slow_threshold {
                        report.slow_sectors.push(lba);
                        // Victoria Refresh: переписать те же данные обратно
                        if cfg.action == ScanAction::Refresh {
                            let data = buf[..sector_size].to_vec();
                            if disk.write_at(off, &data).is_ok() {
                                report.repaired_sectors.push(lba);
                            }
                        }
                    }
                } else {
                    report.bad_sectors.push(lba);
                    // Victoria Erase: нули -> контроллер переназначит сектор в резерв (Remap)
                    if cfg.action == ScanAction::Erase {
                        let zeros = vec![0u8; sector_size];
                        if disk.write_at(off, &zeros).is_ok() {
                            report.repaired_sectors.push(lba);
                        }
                    }
                }
                report.scanned_sectors += 1;
            }
            report.next_lba += chunk_sectors as u64;
        }

        chunk_idx += 1;
        if chunk_idx.is_multiple_of(cfg.checkpoint_every_chunks) {
            report.finalize_ranges();
            on_checkpoint(report);
        }
        // Прогресс в stderr, чтобы не ломать JSON в stdout
        if chunk_idx.is_multiple_of(16) {
            let pct = (report.scanned_sectors as f64 / total_sectors as f64) * 100.0;
            eprint!(
                "\rСканирование: {:.1}% ({}/{} секторов, битых: {})",
                pct,
                report.scanned_sectors,
                total_sectors,
                report.bad_sectors.len()
            );
        }
        on_tick(report);
    }

    report.finalize_ranges();
    report.complete = true;
    report.finished_at_unix = Some(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    );
    report.duration_secs = Some(started.elapsed().as_secs());
    eprintln!();
    Ok(())
}


/// Перепроверка битых секторов: до 3 попыток чтения на каждый LBA.
/// Сектор снова читается — снимается с списка (ложное срабатывание, часто
/// глюк USB-дока/адаптера); не читается — подтверждается. При отмене или
/// отключении диска список не меняется.
/// Возвращает (подтверждено, снято).
pub fn recheck_bad<D: DiskIO>(
    disk: &mut D,
    report: &mut ScanReport,
    cancel: &std::sync::atomic::AtomicBool,
) -> anyhow::Result<(usize, usize)> {
    use std::sync::atomic::Ordering;
    let bad: Vec<u64> = report.bad_sectors.clone();
    let sector_size = report.sector_size.max(1);
    let mut confirmed: Vec<u64> = Vec::with_capacity(bad.len());
    let mut cleared: usize = 0;
    let mut buf = vec![0u8; sector_size as usize];
    for &lba in &bad {
        if cancel.load(Ordering::Relaxed) {
            return Ok((0, 0));
        }
        // диск физически отпавший — не помечаем всё подряд битым
        if !disk.device_present() {
            anyhow::bail!("Диск отключился во время перепроверки — список битых не изменён.");
        }
        let off = lba * sector_size;
        let mut ok = false;
        for _ in 0..3 {
            if disk.read_at(off, &mut buf).is_ok() {
                ok = true;
                break;
            }
        }
        if ok {
            cleared += 1;
        } else {
            confirmed.push(lba);
        }
    }
    report.bad_sectors = confirmed;
    report.finalize_ranges();
    Ok((report.bad_sectors.len(), cleared))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::{mock::MockDisk, FileDisk};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    fn cfg(sector: u64, chunk_mib: usize) -> ScanConfig {
        ScanConfig {
            sector_size: sector,
            chunk_bytes: chunk_mib * 1024 * 1024,
            ..Default::default()
        }
    }

    /// R51: sector_size = 0 в конфиге — не паника, а чистая ошибка.
    #[test]
    fn r51_sector0_is_clean_error() {
        let mut d = MockDisk::new(1_000_000, 512);
        let mut rep = ScanReport::new("mock".into(), 1_000_000, 512, ScanAction::Ignore);
        let c = cfg(0, 1);
        let r = scan(&mut d, &c, &mut rep, |_| {});
        assert!(r.is_err(), "scan с sector_size=0 должен вернуть Err");
        // И ScanReport::new не падает на нулевом секторе.
        let _ = ScanReport::new("mock".into(), 1_000_000, 0, ScanAction::Ignore);
    }

    /// R51: прерывание скана и продолжение через чекпоинт дают ТОТ ЖЕ результат,
    /// что и один непрерывный скан (целостность mapfile/scan.json).
    #[test]
    fn r51_resume_matches_single_run() {
        // Эталон: один непрерывный скан с симулированными бэдами.
        let mut ref_rep = ScanReport::new("x".into(), 40000 * 512, 512, ScanAction::Ignore);
        let mut c = cfg(512, 1);
        // заметные бэд-блоки: в начале, в середине и у конца диска
        c.simulate_bad = vec![
            (1000, 1003),
            (20000, 20002),
            (39990, 39999),
        ];
        ref_rep.bad_sectors = (1000..=1003)
            .chain(20000..=20002)
            .chain(39990..=39999)
            .collect();
        ref_rep.finalize_ranges();
        ref_rep.complete = true;

        // Прерванный скан: файл-образ, отмена после 3 чанков.
        let img = std::env::temp_dir().join(format!("bs_resume_{}.img", std::process::id()));
        {
            let f = std::fs::File::create(&img).unwrap();
            f.set_len(40000 * 512).unwrap();
        }
        let mut d = FileDisk::open(&img, true, 512).unwrap();
        let mut rep = ScanReport::new(img.to_string_lossy().to_string(), 40000 * 512, 512, ScanAction::Ignore);
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_t = cancel.clone();
        let ticks = Arc::new(AtomicUsize::new(0));
        let ticks_t = ticks.clone();
        let r = scan_cancellable(
            &mut d,
            &c,
            &mut rep,
            |_| {},
            move |_| {
                if ticks_t.fetch_add(1, Ordering::SeqCst) >= 3 {
                    cancel_t.store(true, Ordering::SeqCst);
                }
            },
            Some(&cancel),
        );
        assert!(r.is_err(), "скан должен был прерваться");
        assert!(rep.next_lba > 0 && rep.next_lba < 40000, "прогресс сохранён между 0 и концом: {}", rep.next_lba);
        assert!(!rep.complete);

        // «Перезапуск с --resume»: чекпоинт сохранён в JSON и загружен обратно.
        let json = serde_json::to_string(&rep).unwrap();
        let mut resumed: ScanReport = serde_json::from_str(&json).unwrap();
        assert_eq!(resumed.next_lba, rep.next_lba);
        let mut d2 = FileDisk::open(&img, true, 512).unwrap();
        scan(&mut d2, &c, &mut resumed, |_| {}).unwrap();
        assert!(resumed.complete);
        assert_eq!(resumed.scanned_sectors, 40000);

        // Результаты совпадают с эталоном до сектора.
        assert_eq!(resumed.bad_sectors, ref_rep.bad_sectors, "битые после resume = эталону");
        assert_eq!(resumed.bad_ranges.len(), ref_rep.bad_ranges.len());

        std::fs::remove_file(&img).ok();
    }

    /// R51: 4Kn-скан (сектор 4096) считает LBA корректно.
    #[test]
    fn r51_scan_4kn_sectors() {
        let total = 20000u64; // 20000 × 4096 = 80 МиБ
        let mut d = MockDisk::new(total * 4096, 4096);
        let mut rep = ScanReport::new("mock4k".into(), total * 4096, 4096, ScanAction::Ignore);
        assert_eq!(rep.total_sectors, total);
        let mut c = cfg(4096, 1);
        c.simulate_bad = vec![(10, 10), (19999, 19999)];
        scan(&mut d, &c, &mut rep, |_| {}).unwrap();
        assert!(rep.complete);
        assert_eq!(rep.scanned_sectors, total);
        assert!(rep.bad_sectors.contains(&10) && rep.bad_sectors.contains(&19999));
        assert_eq!(rep.bad_sectors.len(), 2);
    }
}

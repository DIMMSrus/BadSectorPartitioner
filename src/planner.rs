//! Планировщик разбивки в обход битых секторов.
//!
//! Метод заимствован у Partition Bad Disk (PBD) и DiskGenius:
//!  1. Битые сектора группируются в диапазоны.
//!  2. Каждый диапазон расширяется на запас (margin) в обе стороны —
//!     соседние сектора часто тоже деградируют, их нельзя отдавать ФС.
//!  3. Границы выравниваются на 1 МиБ (стандарт для GPT / 4K-дисков).
//!  4. Разделы создаются только в "здоровых" промежутках между
//!     расширенными битыми зонами. Битые зоны остаются неразмеченными.
//!
//! Дополнительно: если битых зон слишком много или они разбросаны
//! по всему диску — честно предупреждаем, что диск умирает и
//! разбивка его не спасёт (как пишут Victoria / HDD Guru).

use crate::scanner::ScanReport;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedPartition {
    pub index: usize,
    pub start_lba: u64,
    pub end_lba: u64, // включительно
    pub size_bytes: u64,
    pub size_mib: u64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkippedRange {
    pub start_lba: u64,
    pub end_lba: u64,
    pub size_mib: u64,
    pub reason: String,
    /// Английский вариант причины (R48), индекс совпадает с `reason`.
    #[serde(default)]
    pub reason_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionPlan {
    pub disk_path: String,
    pub disk_size_bytes: u64,
    pub sector_size: u64,
    pub total_sectors: u64,
    pub partitions: Vec<PlannedPartition>,
    pub skipped: Vec<SkippedRange>,
    pub usable_bytes: u64,
    pub wasted_bytes: u64,
    pub warnings: Vec<String>,
    /// Английские варианты предупреждений (R48), индексы совпадают с `warnings`.
    #[serde(default)]
    pub warnings_en: Vec<String>,
    pub table_type: String, // "GPT" или "MBR"
}

fn align_down(v: u64, align: u64) -> u64 {
    v - (v % align)
}
fn align_up(v: u64, align: u64) -> u64 {
    if v.is_multiple_of(align) {
        v
    } else {
        v + (align - v % align)
    }
}

pub fn build_plan(
    report: &ScanReport,
    margin_bytes: u64,
    min_partition_bytes: u64,
    align_bytes: u64,
) -> PartitionPlan {
    // Отчёт приходит из JSON: защита от испорченного файла с sector_size = 0
    // (иначе дальше — деление на ноль и падение).
    let sector = report.sector_size.max(1);
    let total = report.total_sectors;
    let margin_sectors = margin_bytes / sector;
    let align_sectors = (align_bytes / sector).max(1);
    let mut warnings = Vec::new();
    let mut warnings_en: Vec<String> = Vec::new();

    // --- Шаг 1: расширить битые диапазоны на margin ---
    let mut forbidden: Vec<(u64, u64)> = report
        .bad_ranges
        .iter()
        .map(|r| {
            let s = r.start_lba.saturating_sub(margin_sectors);
            let e = (r.end_lba.saturating_add(margin_sectors)).min(total.saturating_sub(1));
            (s, e)
        })
        .collect();
    forbidden.sort();
    // --- Шаг 2: слить пересекающиеся запретные зоны ---
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (s, e) in forbidden {
        if let Some(last) = merged.last_mut() {
            let last: &mut (u64, u64) = last;
            if s <= last.1.saturating_add(1) {
                last.1 = last.1.max(e);
                continue;
            }
        }
        merged.push((s, e));
    }

    // --- Шаг 3: здоровые промежутки = кандидаты в разделы ---
    // Резерв под GPT: Protective MBR + заголовок + записи в начале диска и
    // резервные записи + резервный заголовок в конце. Расчёт динамический —
    // корректен и для 512-байтных секторов (классические 34/33), и для 4Kn
    // (записи занимают 4 сектора вместо 32) — R51.
    let gpt_reserve_start = crate::partition::gpt_first_usable(sector);
    let gpt_reserve_end = crate::partition::gpt_last_usable(total, sector);
    let mut candidates: Vec<(u64, u64)> = Vec::new();
    let mut cursor = gpt_reserve_start;
    for (s, e) in &merged {
        if *s > cursor {
            candidates.push((cursor, (*s).saturating_sub(1)));
        }
        cursor = (*e + 1).max(cursor);
    }
    if gpt_reserve_end >= gpt_reserve_start && cursor <= gpt_reserve_end {
        candidates.push((cursor, gpt_reserve_end));
    }

    // --- Шаг 4: выровнять и отфильтровать по минимальному размеру ---
    let mut partitions = Vec::new();
    let mut skipped: Vec<SkippedRange> = merged
        .iter()
        .map(|(s, e)| SkippedRange {
            start_lba: *s,
            end_lba: *e,
            size_mib: ((*e - *s + 1) * sector) / (1024 * 1024),
            reason: "битые сектора + запас".into(),
            reason_en: "bad sectors + margin".into(),
        })
        .collect();

    for (s, e) in candidates {
        let a_start = align_up(s, align_sectors);
        let a_end = align_down(e + 1, align_sectors).saturating_sub(1);
        if a_end < a_start {
            // Промежуток исчез после выравнивания — не теряем его молча (R51).
            skipped.push(SkippedRange {
                start_lba: s,
                end_lba: e,
                size_mib: ((e - s + 1) * sector) / (1024 * 1024),
                reason: "промежуток исчез после выравнивания".into(),
                reason_en: "gap vanished after alignment".into(),
            });
            continue;
        }
        let size = (a_end - a_start + 1) * sector;
        if size < min_partition_bytes {
            skipped.push(SkippedRange {
                start_lba: a_start,
                end_lba: a_end,
                size_mib: size / (1024 * 1024),
                reason: format!("слишком мал (< {} Мб)", min_partition_bytes / 1_000_000),
                reason_en: format!("too small (< {} MB)", min_partition_bytes / 1_000_000),
            });
            continue;
        }
        let idx = partitions.len() + 1;
        partitions.push(PlannedPartition {
            index: idx,
            start_lba: a_start,
            end_lba: a_end,
            size_bytes: size,
            size_mib: size / (1024 * 1024),
            label: format!("Healthy-{}", idx),
        });
    }
    skipped.sort_by_key(|r| r.start_lba);

    let usable: u64 = partitions.iter().map(|p| p.size_bytes).sum();
    let wasted = report.disk_size_bytes.saturating_sub(usable);

    // --- Предупреждения (честный триаж как у Victoria/Hard Disk Sentinel) ---
    let bad_count = report.bad_sectors.len() as u64;
    if bad_count == 0 {
        warnings.push("Битых секторов не найдено — можно размечать весь диск обычным способом.".into());
        warnings_en.push("No bad sectors found — the whole drive can be partitioned normally.".into());
    }
    if bad_count > 0 && merged.len() > 20 {
        warnings.push(format!(
            "Битые зоны разбросаны по всему диску ({} зон). Разбивка даст много мелких разделов — диск, скорее всего, умирает. Рекомендуется замена, а не изоляция.",
            merged.len()
        ));
        warnings_en.push(format!(
            "Bad zones are scattered across the whole drive ({} zones). Splitting would produce many tiny partitions — the drive is most likely dying. Replacement rather than isolation is recommended.",
            merged.len()
        ));
    }
    if bad_count > 1000 {
        warnings.push(format!(
            "Очень много битых секторов ({}). Изоляция разбивкой ненадёжна: новые битые сектора будут появляться внутри «здоровых» разделов.",
            bad_count
        ));
        warnings_en.push(format!(
            "Far too many bad sectors ({}). Isolation by splitting is unreliable: new bad sectors will appear inside the “healthy” partitions.",
            bad_count
        ));
    }
    if !report.slow_sectors.is_empty() {
        warnings.push(format!(
            "Есть {} медленных секторов — они могут стать битыми. Рассмотрите режим Refresh перед разметкой.",
            report.slow_sectors.len()
        ));
        warnings_en.push(format!(
            "There are {} slow sectors — they may go bad. Consider the Refresh mode before partitioning.",
            report.slow_sectors.len()
        ));
    }
    if partitions.is_empty() {
        warnings.push("Не осталось ни одного здорового промежутка достаточного размера. Диск нельзя использовать.".into());
        warnings_en.push("No healthy gap of sufficient size is left. The drive cannot be used.".into());
    }
    if partitions.len() > 128 {
        warnings.push("Более 128 разделов — GPT не поддерживает столько. Увеличьте margin/min-size.".into());
        warnings_en.push("More than 128 partitions — GPT does not support that many. Increase margin/min-size.".into());
    }

    // Планировщик всегда предлагает GPT — без лимита 2 ТБ и 4 разделов.
    // MBR остаётся выбором пользователя в GUI; write_mbr сам отклонит диск > 2 ТБ.
    let table_type = "GPT".to_string();

    PartitionPlan {
        disk_path: report.disk_path.clone(),
        disk_size_bytes: report.disk_size_bytes,
        sector_size: sector,
        total_sectors: total,
        partitions,
        skipped,
        usable_bytes: usable,
        wasted_bytes: wasted,
        warnings,
        warnings_en,
        table_type,
    }
}

pub fn print_plan(plan: &PartitionPlan) {
    println!("=== План разбивки: {} ===", plan.disk_path);
    println!(
        "Диск: {} Мб ({} секторов по {} байт), таблица: {}",
        plan.disk_size_bytes / 1_000_000,
        plan.total_sectors,
        plan.sector_size,
        plan.table_type
    );
    println!("\nЗдоровые разделы ({}):", plan.partitions.len());
    for p in &plan.partitions {
        println!(
            "  [{}] {} : LBA {}..{} ({} Мб)",
            p.index,
            p.label,
            p.start_lba,
            p.end_lba,
            p.size_mib.saturating_mul(1_048_576) / 1_000_000
        );
    }
    println!("\nПропускаемые зоны ({}):", plan.skipped.len());
    for s in &plan.skipped {
        println!(
            "  LBA {}..{} ({} Мб) — {}",
            s.start_lba,
            s.end_lba,
            s.size_mib.saturating_mul(1_048_576) / 1_000_000,
            s.reason
        );
    }
    println!(
        "\nИтого полезно: {} Мб, в битых/запасе: {} Мб",
        plan.usable_bytes / 1_000_000,
        plan.wasted_bytes / 1_000_000
    );
    if !plan.warnings.is_empty() {
        println!("\n⚠️  Предупреждения:");
        for w in &plan.warnings {
            println!("  - {}", w);
        }
    }
}


#[cfg(test)]
mod tests {
    /// R48: EN-варианты предупреждений идут вровень с русскими; причины пропусков двуязычны.
    #[test]
    fn r48_warnings_en_parity() {
        use crate::scanner::{ScanAction, ScanReport};
        let mut rep = ScanReport::new(
            r"\\.\PHYSICALDRIVE1".to_string(),
            4_000_000 * 512,
            512,
            ScanAction::Ignore,
        );
        rep.total_sectors = 4_000_000;
        rep.complete = true;
        rep.bad_sectors = vec![1_500_000, 1_500_001, 2_500_000];
        rep.finalize_ranges();
        let plan = super::build_plan(&rep, 16 * 1024 * 1024, 100 * 1024 * 1024, 1024 * 1024);
        assert_eq!(plan.warnings.len(), plan.warnings_en.len());
        for (ru, en) in plan.warnings.iter().zip(plan.warnings_en.iter()) {
            assert!(!ru.is_empty() && !en.is_empty());
        }
        for s in &plan.skipped {
            assert!(!s.reason.is_empty());
            assert!(!s.reason_en.is_empty());
        }
    }
}

#[cfg(test)]
mod r51_tests {
    use super::*;
    use crate::scanner::{ScanAction, ScanReport};

    fn rep(total: u64, sector: u64, bad: Vec<u64>) -> ScanReport {
        let mut r = ScanReport::new(
            r"\\.\PHYSICALDRIVE0".to_string(),
            total * sector,
            sector,
            ScanAction::Ignore,
        );
        r.total_sectors = total;
        r.bad_sectors = bad;
        r.finalize_ranges();
        r
    }

    /// R51: испорченный scan.json с sector_size = 0 не должен паниковать.
    #[test]
    fn sector0_report_no_panic() {
        let r = rep(100_000, 0, vec![50_000]);
        let plan = build_plan(&r, 16 * 1024 * 1024, 100 * 1024 * 1024, 1024 * 1024);
        assert!(plan.partitions.is_empty() || !plan.partitions.is_empty()); // просто дожили
        assert!(!plan.warnings.is_empty());
    }

    /// R51: битые сектора в зоне GPT-резерва (LBA 0..34) — план строится,
    /// ни один раздел не залезает в резерв заголовков.
    #[test]
    fn bad_in_gpt_head_zone() {
        let total = 2_000_000u64;
        let r = rep(total, 512, vec![3, 5, 40]);
        let plan = build_plan(&r, 0, 1024 * 1024, 1024 * 1024);
        for p in &plan.partitions {
            assert!(p.start_lba >= 34, "раздел не может начинаться до LBA 34: {}", p.start_lba);
        }
    }

    /// R51: битые сектора в самом конце (зона резервного GPT) — план строится,
    /// разделы не выходят за last usable.
    #[test]
    fn bad_in_gpt_tail_zone() {
        let total = 2_000_000u64;
        let r = rep(total, 512, vec![total - 3, total - 5]);
        let plan = build_plan(&r, 0, 1024 * 1024, 1024 * 1024);
        for p in &plan.partitions {
            assert!(p.end_lba <= total - 34, "раздел залез в резерв: {}", p.end_lba);
        }
    }

    /// R51: диск из 100% бэдов — разделов нет, есть честное предупреждение, паники нет.
    #[test]
    fn fully_bad_disk() {
        let total = 5000u64;
        let bad: Vec<u64> = (0..total).collect();
        let r = rep(total, 512, bad);
        let plan = build_plan(&r, 16 * 1024 * 1024, 100 * 1024 * 1024, 1024 * 1024);
        assert!(plan.partitions.is_empty());
        assert!(plan
            .warnings
            .iter()
            .any(|w| w.contains("Нельзя") || w.contains("нельзя") || w.contains("здорового")));
    }

    /// R51: перекрытие маржи соседних зон — зоны сливаются в одну пропускную.
    #[test]
    fn margin_overlap_merges() {
        let total = 2_000_000u64;
        let r = rep(total, 512, vec![500_000, 500_100]);
        let plan = build_plan(&r, 16 * 1024 * 1024, 1024 * 1024, 1024 * 1024);
        let merged_zones = plan
            .skipped
            .iter()
            .filter(|s| s.reason == "битые сектора + запас")
            .count();
        assert_eq!(merged_zones, 1, "две близкие зоны должны слиться маржой в одну");
    }

    /// R51: маржа у края диска не уходит в минус и не за пределы диска.
    #[test]
    fn margin_clamped_at_edges() {
        let total = 2_000_000u64;
        let r = rep(total, 512, vec![3, total - 4]);
        let plan = build_plan(&r, 16 * 1024 * 1024, 1024 * 1024, 1024 * 1024);
        for s in &plan.skipped {
            assert!(s.end_lba < total, "зона за пределами диска");
        }
    }

    /// R51: здоровая щель меньше минимального раздела попадает в skipped с причиной.
    #[test]
    fn tiny_gap_is_skipped_with_reason() {
        let total = 2_000_000u64;
        // маржа 4096 секторов (1 МиБ) с каждой стороны; между бэдами щель ~91 800
        // секторов (~45 МиБ) — больше маржи (зоны не сливаются), но меньше 100 МиБ
        let r = rep(total, 512, vec![1_000_000, 1_100_000]);
        let plan = build_plan(&r, 1024 * 1024, 100 * 1024 * 1024, 1024 * 1024);
        assert_eq!(plan.partitions.len(), 2, "два больших здоровых куска");
        assert!(plan
            .skipped
            .iter()
            .any(|s| s.reason.contains("слишком мал") || s.reason_en.contains("too small")));
    }

    /// R51: 4Kn — GPT-резерв динамический (записи занимают 4 сектора, а не 32).
    #[test]
    fn plan_4kn_dynamic_reserve() {
        let total = 100_000u64;
        assert_eq!(crate::partition::gpt_first_usable(4096), 6);
        assert_eq!(crate::partition::gpt_last_usable(total, 4096), total - 6);
        assert_eq!(crate::partition::gpt_first_usable(512), 34);
        assert_eq!(crate::partition::gpt_last_usable(total, 512), total - 34);
        let r = rep(total, 4096, vec![50_000]);
        let plan = build_plan(&r, 4 * 1024 * 1024, 8 * 1024 * 1024, 1024 * 1024);
        for p in &plan.partitions {
            assert!(p.start_lba >= 6, "4Kn: раздел не может начинаться раньше LBA 6");
            assert!(p.end_lba <= total - 6);
        }
    }
}

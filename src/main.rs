//! badsector-partitioner — сканер битых секторов + разбивка в обход них.
//!
//! Алгоритмы собраны из современных утилит:
//!  - GNU ddrescue: быстрый проход чанками + посекторный fallback + mapfile/resume
//!  - Victoria HDD/SSD: карта Good/Slow/Bad + действия Ignore/Refresh/Erase
//!  - Partition Bad Disk (PBD) / DiskGenius: изоляция разбивкой, GPT/MBR
//!  - smartmontools / CrystalDiskInfo: SMART-триаж (05/C5/C6)
//!  - badblocks: опциональный деструктивный тест паттернами (через Erase)
//!
//! ⚠️  БЕЗОПАСНОСТЬ:
//!  - Никогда не запускай на системном диске (где стоит ОС).
//!  - Сначала сделай образ/бэкап (ddrescue, Clonezilla, Macrium Reflect).
//!  - Apply полностью стирает таблицу разделов. Данные на диске будут потеряны.
//!  - Для сырого диска нужен root (Linux) / Administrator (Windows).

use anyhow::{Context, Result};
use badsector_partitioner::{disk, partition, planner, scanner, smart, wininfo};
use clap::{Parser, Subcommand};
use disk::{DiskIO, FileDisk};
use scanner::{ScanAction, ScanConfig, ScanReport};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Parser, Debug)]
#[command(name = "badsector-partitioner", version, about = "Сканер битых секторов и разбивка диска в обход них")]
struct Cli {
    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Список дисков
    List,
    /// Разметка дисков (как в «Управлении дисками»): разделы, тома, свободное место
    Layout,
    /// SMART-триаж диска (через smartctl)
    Smart {
        #[arg(long)]
        disk: PathBuf,
    },
    /// Сканирование поверхности
    Scan {
        /// Путь к диску: /dev/sdX (Linux), \\.\PhysicalDriveX (Windows) или файл-образ для теста
        #[arg(long)]
        disk: PathBuf,
        /// Размер сектора в байтах
        #[arg(long, default_value_t = 512)]
        sector_size: u64,
        /// Размер чанка для быстрого прохода, МиБ
        #[arg(long, default_value_t = 4)]
        chunk_mib: usize,
        /// Порог «медленного» сектора, мс
        #[arg(long, default_value_t = 50)]
        slow_ms: u64,
        /// Действие при находке: ignore | refresh | erase
        #[arg(long, default_value = "ignore")]
        action: String,
        /// Куда сохранить отчёт (mapfile)
        #[arg(long, default_value = "scan.json")]
        output: PathBuf,
        /// Продолжить с места остановки (читает output)
        #[arg(long)]
        resume: bool,
        /// Только для тестов: симулировать битые LBA, напр. "1000-1010,5000"
        #[arg(long)]
        simulate_bad: Option<String>,
        /// Открыть только для чтения (для scan всегда рекомендуется)
        #[arg(long)]
        read_only: bool,
    },
    /// Построить план разбивки из отчёта сканирования
    Plan {
        #[arg(long, default_value = "scan.json")]
        scan: PathBuf,
        /// Запас вокруг битых зон, МиБ
        #[arg(long, default_value_t = 16)]
        margin_mib: u64,
        /// Минимальный размер раздела, МиБ
        #[arg(long, default_value_t = 100)]
        min_partition_mib: u64,
        /// Выравнивание, МиБ
        #[arg(long, default_value_t = 1)]
        align_mib: u64,
        #[arg(long, default_value = "plan.json")]
        output: PathBuf,
    },
    /// Применить план: записать GPT на диск
    Apply {
        #[arg(long, default_value = "plan.json")]
        plan: PathBuf,
        /// Путь к диску (должен совпадать с планом)
        #[arg(long)]
        disk: PathBuf,
        /// Размер сектора
        #[arg(long, default_value_t = 512)]
        sector_size: u64,
        /// Подтверждение: я понимаю, что данные будут стёрты
        #[arg(long)]
        yes_i_know: bool,
        /// Только показать скрипты, ничего не писать
        #[arg(long)]
        dry_run: bool,
        /// Номер диска для diskpart-скрипта (Windows)
        #[arg(long, default_value_t = 1)]
        disk_number: u32,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Commands::List => {
            for d in disk::list_disks() {
                println!("{}", d);
            }
            #[cfg(target_os = "linux")]
            println!("\nПодсказка: сырой диск — /dev/sdX или /dev/nvmeXnY. Нужен root: sudo ...");
            #[cfg(target_os = "windows")]
            println!("\nПодсказка: сырой диск — \\\\.\\PhysicalDriveX. Запуск от Администратора.");
            Ok(())
        }
        Commands::Layout => {
            for d in wininfo::enumerate(false) {
                let name = if d.is_file {
                    d.path.clone()
                } else {
                    format!("Физический диск {}", d.number)
                };
                println!("=== {} · {} · {} ===", name, d.model, smart::fmt_decimal_gb(d.size));
                match &d.layout {
                    None => println!("  (разметка недоступна)"),
                    Some(lay) => {
                        println!(
                            "  Стиль: {}",
                            lay.style.unwrap_or("не определён")
                        );
                        let segs = lay.segments(d.size, 16 * 1024 * 1024);
                        for (off, len, row) in segs {
                            match row {
                                None => println!(
                                    "  [свободно] {}..{}  ({})",
                                    off,
                                    off + len,
                                    smart::fmt_decimal_gb(len)
                                ),
                                Some(r) => {
                                    let mut tags = r.tags.clone();
                                    tags.push(r.type_ru.clone());
                                    println!(
                                        "  #{} {} {}  {}  {}  ({})",
                                        r.number.map(|n| n.to_string()).unwrap_or_else(|| "-".into()),
                                        off,
                                        len,
                                        if r.letters.is_empty() {
                                            String::new()
                                        } else {
                                            format!("[{}]", r.letters.join(", "))
                                        },
                                        smart::fmt_decimal_gb(len),
                                        tags.join(", ")
                                    );
                                }
                            }
                        }
                    }
                }
                println!();
            }
            Ok(())
        }
        Commands::Smart { disk } => {
            let s = smart::check_smart(&disk)?;
            smart::print_smart(&s);
            Ok(())
        }
        Commands::Scan {
            disk,
            sector_size,
            chunk_mib,
            slow_ms,
            action,
            output,
            resume,
            simulate_bad,
            read_only,
        } => {
            let act = ScanAction::from_str(&action)?;
            // Erase/Refresh пишут на диск — запрещаем read_only и требуем явного подтверждения
            if act != ScanAction::Ignore && read_only {
                anyhow::bail!("Действия refresh/erase пишут на диск — нельзя с --read-only");
            }
            if act == ScanAction::Erase {
                eprintln!("⚠️  ВНИМАНИЕ: режим Erase ЗАТРЁТ данные в битых секторах (как Victoria Erase).");
                eprintln!("   Продолжай только если уже сделал бэкап/образ диска!");
            }

            let mut d = FileDisk::open(&disk, read_only || act == ScanAction::Ignore, sector_size)
                .context("Открытие диска")?;
            let size = d.size_bytes();
            println!("Диск: {} ({} Мб), сектор: {} байт", disk.display(), size / 1_000_000, sector_size);

            let mut report = if resume && output.exists() {
                let txt = std::fs::read_to_string(&output)?;
                let r: ScanReport = serde_json::from_str(&txt)?;
                // R51: чекпоинт валиден, только если он с этого же диска, с тем же
                // размером сектора и укладывается в фактический размер диска.
                if r.sector_size != sector_size {
                    anyhow::bail!(
                        "Чекпоинт {} сделан с размером сектора {}, а сейчас указан {} — продолжение невозможно. Запусти скан заново без --resume.",
                        output.display(), r.sector_size, sector_size
                    );
                }
                if r.disk_size_bytes != size {
                    anyhow::bail!(
                        "Чекпоинт {} сделан с диска на {} байт, а сейчас диск {} байт — продолжение невозможно.",
                        output.display(), r.disk_size_bytes, size
                    );
                }
                if r.next_lba > r.total_sectors {
                    anyhow::bail!("Чекпоинт повреждён: next_lba {} больше total_sectors {}.", r.next_lba, r.total_sectors);
                }
                println!("Продолжаю с LBA {} (уже найдено битых: {})", r.next_lba, r.bad_sectors.len());
                r
            } else {
                ScanReport::new(disk.to_string_lossy().to_string(), size, sector_size, act)
            };

            let sim = match &simulate_bad {
                Some(s) => disk::parse_simulate_bad(s)?,
                None => Vec::new(),
            };

            let cfg = ScanConfig {
                sector_size,
                chunk_bytes: chunk_mib * 1024 * 1024,
                slow_threshold: std::time::Duration::from_millis(slow_ms),
                action: act,
                simulate_bad: sim,
                ..Default::default()
            };

            let out_clone = output.clone();
            scanner::scan(&mut d, &cfg, &mut report, |r| {
                if let Ok(txt) = serde_json::to_string_pretty(r) {
                    let _ = std::fs::write(&out_clone, txt);
                }
            })?;

            std::fs::write(&output, serde_json::to_string_pretty(&report)?)?;
            println!("\nГотово. Битых: {}, медленных: {}, диапазонов: {}", report.bad_sectors.len(), report.slow_sectors.len(), report.bad_ranges.len());
            for r in &report.bad_ranges {
                println!("  LBA {}..{} ({} секторов)", r.start_lba, r.end_lba, r.count);
            }
            println!("Отчёт: {}", output.display());
            Ok(())
        }
        Commands::Plan {
            scan,
            margin_mib,
            min_partition_mib,
            align_mib,
            output,
        } => {
            let report: ScanReport = serde_json::from_str(&std::fs::read_to_string(&scan)?)?;
            let plan = planner::build_plan(
                &report,
                margin_mib * 1024 * 1024,
                min_partition_mib * 1024 * 1024,
                align_mib * 1024 * 1024,
            );
            planner::print_plan(&plan);
            std::fs::write(&output, serde_json::to_string_pretty(&plan)?)?;
            println!("\nПлан сохранён: {}", output.display());
            Ok(())
        }
        Commands::Apply {
            plan,
            disk,
            sector_size,
            yes_i_know,
            dry_run,
            disk_number,
        } => {
            let plan: planner::PartitionPlan = serde_json::from_str(&std::fs::read_to_string(&plan)?)?;
            planner::print_plan(&plan);

            println!("\n--- parted script ---");
            println!("{}", partition::generate_parted_script(&plan));
            println!("--- diskpart script (disk {}) ---", disk_number);
            println!("{}", partition::generate_diskpart_script(&plan, disk_number));

            if dry_run {
                println!("\nDry-run: ничего не записано.");
                return Ok(());
            }
            if !yes_i_know {
                anyhow::bail!("Отказ: нужен флаг --yes-i-know. Apply стирает таблицу разделов!");
            }
            if plan.partitions.is_empty() {
                anyhow::bail!("В плане нет разделов — применять нечего.");
            }
            #[cfg(target_os = "linux")]
            {
                if disk::is_mounted_linux(&disk) {
                    anyhow::bail!("Диск смонтирован! Отмонтируй его (umount) перед разметкой.");
                }
            }

            let mut d = FileDisk::open(&disk, false, sector_size)?;
            if d.size_bytes() < plan.disk_size_bytes {
                // План с большего диска на меньший = запись уйдёт за край диска
                // и оборвётся на середине. Отказываемся ДО записи (R51).
                anyhow::bail!(
                    "Размер диска ({}) меньше, чем в плане ({}): план от другого диска. Запись отклонена.",
                    d.size_bytes(),
                    plan.disk_size_bytes
                );
            }
            if d.size_bytes() != plan.disk_size_bytes {
                eprintln!("⚠️  Размер диска ({}) не совпадает с планом ({}). Продолжаю по плану...", d.size_bytes(), plan.disk_size_bytes);
            }
            // R51: тип таблицы берём из плана (раньше CLI всегда писал GPT,
            // даже если план был построен как MBR).
            match plan.table_type.as_str() {
                "MBR" => partition::write_mbr(&mut d, &plan)?,
                _ => partition::write_gpt(&mut d, &plan)?,
            }
            let kind = if plan.table_type == "MBR" { "MBR" } else { "GPT" };
            println!("\n✅ {kind} записан и подтверждён перечитыванием. Теперь создай файловые системы, например:");
            println!("   Linux:  mkfs.ext4 /dev/sdX1, mkfs.ext4 /dev/sdX2, ...");
            println!("   Windows: отформатируй разделы в «Управлении дисками» (НЕ делай «Инициализировать диск»!)");
            Ok(())
        }
    }
}

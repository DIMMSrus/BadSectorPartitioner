//! badsector-partitioner — библиотека: сканер битых секторов + разбивка в обход них.
//!
//! Используется CLI (badsector-partitioner) и GUI (badsector-gui).
//!
//! Алгоритмы собраны из современных утилит:
//!  - GNU ddrescue: быстрый проход чанками + посекторный fallback + mapfile/resume
//!  - Victoria HDD/SSD: карта Good/Slow/Bad + действия Ignore/Refresh/Erase
//!  - Partition Bad Disk (PBD) / DiskGenius: изоляция разбивкой, GPT/MBR
//!  - smartmontools / CrystalDiskInfo: SMART-триаж (05/C5/C6)

pub mod disk;
pub mod partition;
pub mod planner;
pub mod scanner;
pub mod smart;
pub mod vendor_bin;
pub mod i18n;
pub mod wininfo;

#[cfg(feature = "gui")]
pub mod gui;

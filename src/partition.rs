//! Запись таблицы разделов GPT (и MBR-совместимого protective MBR).
//!
//! Реализация на чистом Rust без внешних утилит — как у sgdisk/parted,
//! но встроенная. GPT выбран по умолчанию: нет лимита 2 ТБ и 4 разделов,
//! что важно, когда битые зоны дробят диск на много кусков.
//!
//! Раскладка GPT:
//!   LBA 0      — Protective MBR (0xEE, один раздел на весь диск)
//!   LBA 1      — GPT Header ("EFI PART")
//!   LBA 2..33  — Partition Entries (128 записей × 128 байт)
//!   ... разделы ...
//!   последние 33 LBA — резервная копия заголовка и записей

use crate::disk::DiskIO;
use crate::planner::PartitionPlan;
use anyhow::{bail, Context, Result};
use std::time::{SystemTime, UNIX_EPOCH};

// ---------- CRC32 (IEEE, как в GPT) ----------
fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, cell) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        *cell = c;
    }
    let mut crc = 0xFFFFFFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFFFFFF
}

fn guid_bytes(seed: u64) -> [u8; 16] {
    // Простой детерминированный GUID v4-подобный из seed + времени.
    // Для настоящих GUID лучше rand, но нам достаточно уникальности в пределах диска.
    let mut x = seed ^ 0x9E3779B97F4A7C15u64;
    let mut out = [0u8; 16];
    for slot in out.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *slot = (x >> 32) as u8;
    }
    out[6] = (out[6] & 0x0F) | 0x40; // version 4
    out[8] = (out[8] & 0x3F) | 0x80; // variant
    out
}

fn write_u32_le(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}
fn write_u64_le(buf: &mut [u8], off: usize, v: u64) {
    buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

const GPT_SIG: &[u8; 8] = b"EFI PART";
const LINUX_FS_GUID: [u8; 16] = [
    0xAF, 0x3D, 0x69, 0xD8, 0x83, 0x84, 0x72, 0x47, 0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47, 0x7D, 0xE4,
];
// Примечание: GUID в GPT хранится в little-endian для первых трёх полей.
// Значение выше — байтовое представление Linux filesystem GUID
// 0FC63DAF-8483-4772-8E79-3D69D8477DE4 в порядке записи на диск.

/// Сколько секторов занимает область записей разделов (128 × 128 байт)
/// при данном размере сектора. 512 → 32 (LBA 2..33), 4096 → 4 (LBA 2..5).
pub fn gpt_entries_sectors(sector_size: u64) -> u64 {
    let b = (128u64 * 128).div_ceil(sector_size.max(1));
    b.max(1)
}

/// Первый пригодный для разделов LBA (после Protective MBR + заголовка + записей).
/// Для 512-байтных секторов это классические 34; для 4Kn — 6 (записи занимают 4 сектора).
pub fn gpt_first_usable(sector_size: u64) -> u64 {
    2 + gpt_entries_sectors(sector_size)
}

/// Последний пригодный LBA (перед резервными записями + резервным заголовком).
/// Для 512: total - 34; для 4096: total - 6.
pub fn gpt_last_usable(total_sectors: u64, sector_size: u64) -> u64 {
    total_sectors
        .saturating_sub(1)
        .saturating_sub(gpt_entries_sectors(sector_size))
        .saturating_sub(1)
}

/// Проверка записанной таблицы перечитыванием с диска: подписи, CRC заголовков,
/// CRC записей и совпадение первой записи с планом. Вызывается после каждой
/// записи GPT — «успех» без подтверждения чтением не засчитывается (R30/R51).
pub fn verify_gpt_on_disk<D: DiskIO>(
    disk: &mut D,
    plan: &PartitionPlan,
) -> Result<()> {
    let sector = plan.sector_size as usize;
    let total = plan.total_sectors;
    let entries_sectors = gpt_entries_sectors(plan.sector_size);

    let mut lba0 = vec![0u8; sector];
    let mut hdr = vec![0u8; sector];
    let mut bhdr = vec![0u8; sector];
    disk.read_at(0, &mut lba0)
        .context("Перечитывание: не удалось прочитать LBA 0")?;
    disk.read_at(sector as u64, &mut hdr)
        .context("Перечитывание: не удалось прочитать GPT-заголовок")?;
    disk.read_at((total - 1) * sector as u64, &mut bhdr)
        .context("Перечитывание: не удалось прочитать резервный GPT-заголовок")?;

    if lba0[510] != 0x55 || lba0[511] != 0xAA {
        bail!("Перечитывание: Protective MBR не имеет подписи 55 AA — запись не подтвердилась");
    }
    if &hdr[0..8] != GPT_SIG {
        bail!("Перечитывание: основной GPT-заголовок не содержит подписи \"EFI PART\"");
    }
    if &bhdr[0..8] != GPT_SIG {
        bail!("Перечитывание: резервный GPT-заголовок (конец диска) не содержит подписи \"EFI PART\"");
    }

    // CRC заголовков: поле CRC (offset 16) при подсчёте обнуляется.
    let stored_crc = u32::from_le_bytes(hdr[16..20].try_into().unwrap());
    hdr[16..20].fill(0);
    if crc32(&hdr[..92]) != stored_crc {
        bail!("Перечитывание: CRC основного GPT-заголовка не совпал");
    }
    let stored_bcrc = u32::from_le_bytes(bhdr[16..20].try_into().unwrap());
    bhdr[16..20].fill(0);
    if crc32(&bhdr[..92]) != stored_bcrc {
        bail!("Перечитывание: CRC резервного GPT-заголовка не совпал");
    }

    // CRC области записей — сверяем с полем заголовка, читая записи с диска.
    let mut entries = vec![0u8; entries_sectors as usize * sector];
    let entries_lba = u64::from_le_bytes(hdr[72..80].try_into().unwrap());
    disk.read_at(entries_lba * sector as u64, &mut entries)
        .context("Перечитывание: не удалось прочитать область записей")?;
    let stored_ecrc = u32::from_le_bytes(hdr[88..92].try_into().unwrap());
    if crc32(&entries) != stored_ecrc {
        bail!("Перечитывание: CRC записей разделов не совпал");
    }

    // Первая запись плана должна быть видна на диске байт в байт (start/end LBA).
    // Записи прочитаны с LBA, указанного в заголовке; первая запись — в начале
    // этого буфера (offset 0, поля start/end по +32/+40).
    if let Some(p) = plan.partitions.first() {
        let off = 0;
        let d_start = u64::from_le_bytes(entries[off + 32..off + 40].try_into().unwrap());
        let d_end = u64::from_le_bytes(entries[off + 40..off + 48].try_into().unwrap());
        if d_start != p.start_lba || d_end != p.end_lba {
            bail!(
                "Перечитывание: первая запись раздела на диске (LBA {d_start}..{d_end}) не совпадает с планом (LBA {}..{})",
                p.start_lba, p.end_lba
            );
        }
    }
    Ok(())
}

pub fn write_gpt<D: DiskIO>(disk: &mut D, plan: &PartitionPlan) -> Result<()> {
    let sector = plan.sector_size as usize;
    let total = plan.total_sectors;
    if plan.partitions.len() > 128 {
        anyhow::bail!("Слишком много разделов для GPT (макс 128)");
    }
    if plan.sector_size < 512 {
        anyhow::bail!(
            "Размер сектора {} байт не поддерживается для GPT (нужно ≥ 512)",
            plan.sector_size
        );
    }
    let entries_sectors = gpt_entries_sectors(plan.sector_size);
    if total < 2 * entries_sectors + 4 {
        anyhow::bail!("Диск слишком мал для GPT ({} секторов)", total);
    }
    // Префлайт: план должен целиком помещаться на диск, иначе запись резервного
    // заголовка упала бы посередине и диск остался бы в полузаписанном состоянии.
    let disk_sectors = disk.size_bytes() / plan.sector_size.max(1);
    if plan.sector_size > 0 && disk_sectors < total {
        anyhow::bail!(
            "План рассчитан на {} секторов, а диск вмещает {} — запись отклонена (чужой план или изменился диск)",
            total, disk_sectors
        );
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let disk_guid = guid_bytes(now ^ total);

    // --- Partition Entries (LBA 2..) ---
    let entries_bytes = (entries_sectors * plan.sector_size) as usize;
    let mut entries = vec![0u8; entries_bytes];
    for (i, p) in plan.partitions.iter().enumerate() {
        let off = i * 128;
        let type_guid = LINUX_FS_GUID;
        let uniq = guid_bytes(now ^ (p.start_lba.wrapping_mul(0x100000001B3)) ^ (i as u64));
        entries[off..off + 16].copy_from_slice(&type_guid);
        entries[off + 16..off + 32].copy_from_slice(&uniq);
        write_u64_le(&mut entries, off + 32, p.start_lba);
        write_u64_le(&mut entries, off + 40, p.end_lba);
        // Name: UTF-16LE, до 36 символов
        let name: Vec<u16> = p.label.chars().take(36).map(|c| c as u16).collect();
        for (j, ch) in name.iter().enumerate() {
            let o = off + 56 + j * 2;
            entries[o..o + 2].copy_from_slice(&ch.to_le_bytes());
        }
    }
    let entries_crc = crc32(&entries);

    let first_usable = gpt_first_usable(plan.sector_size);
    let last_usable = gpt_last_usable(total, plan.sector_size);
    let backup_entries_lba = total - 1 - entries_sectors;

    // --- GPT Header (LBA 1) ---
    let mut hdr = vec![0u8; sector];
    hdr[0..8].copy_from_slice(GPT_SIG);
    write_u32_le(&mut hdr, 8, 0x00010000); // revision 1.0
    write_u32_le(&mut hdr, 12, 92); // header size
    write_u32_le(&mut hdr, 16, 0);
    write_u32_le(&mut hdr, 20, 0);
    write_u64_le(&mut hdr, 24, 1); // current LBA
    write_u64_le(&mut hdr, 32, total - 1); // backup LBA
    write_u64_le(&mut hdr, 40, first_usable);
    write_u64_le(&mut hdr, 48, last_usable);
    hdr[56..72].copy_from_slice(&disk_guid);
    write_u64_le(&mut hdr, 72, 2); // entries LBA
    write_u32_le(&mut hdr, 80, 128); // num entries
    write_u32_le(&mut hdr, 84, 128); // entry size
    write_u32_le(&mut hdr, 88, entries_crc);
    let hdr_crc = crc32(&hdr[..92]);
    write_u32_le(&mut hdr, 16, hdr_crc);

    // --- Backup-заголовок (последний LBA) ---
    let mut bhdr = hdr.clone();
    write_u64_le(&mut bhdr, 24, total - 1); // current = backup
    write_u64_le(&mut bhdr, 32, 1); // backup = primary
    write_u64_le(&mut bhdr, 72, backup_entries_lba);
    write_u32_le(&mut bhdr, 16, 0);
    let bcrc = crc32(&bhdr[..92]);
    write_u32_le(&mut bhdr, 16, bcrc);

    // --- Protective MBR (LBA 0) ---
    let mut mbr = vec![0u8; sector];
    mbr[448] = 0x02;
    mbr[450] = 0xEE;
    mbr[451] = 0xFF;
    mbr[452] = 0xFF;
    mbr[453] = 0xFF;
    write_u32_le(&mut mbr, 454, 1);
    let mbr_size = if total > u32::MAX as u64 { u32::MAX } else { total as u32 };
    write_u32_le(&mut mbr, 458, mbr_size);
    mbr[510] = 0x55;
    mbr[511] = 0xAA;

    // Порядок записи — как у sgdisk: сначала хвост диска (резервные записи +
    // резервный заголовок), потом основные записи, основной заголовок и только
    // затем Protective MBR. Если процесс оборвётся посреди записи, на диске не
    // останется валидного ОСНОВНОГО заголовка — ОС не примет «половину» GPT
    // за целую таблицу, и запись можно просто повторить.
    disk.write_at(backup_entries_lba * sector as u64, &entries)?;
    disk.write_at((total - 1) * sector as u64, &bhdr)?;
    disk.write_at(2 * sector as u64, &entries)?;
    disk.write_at(sector as u64, &hdr)?;
    disk.write_at(0, &mbr)?;

    disk.sync()?;

    // Подтверждение перечитыванием (CRC + подписи + сверка первой записи).
    verify_gpt_on_disk(disk, plan)?;
    Ok(())
}

/// Запись MBR-таблицы разделов (R32: выбор GPT/MBR в планах).
/// До 4 основных разделов, тип 0x07 (NTFS/exFAT). При конвертации с GPT
/// затирает остатки GPT (LBA 1..34 и последние 33 LBA), чтобы Windows
/// гарантированно увидела MBR. Возвращает Ok(false), если проверка
/// перечитыванием не прошла.
pub fn write_mbr<D: DiskIO>(disk: &mut D, plan: &PartitionPlan) -> Result<()> {
    let sector = plan.sector_size as usize;
    let total = plan.total_sectors;
    if plan.partitions.len() > 4 {
        anyhow::bail!(
            "MBR поддерживает максимум 4 основных раздела (в плане {}). Используй GPT.",
            plan.partitions.len()
        );
    }
    if total > u32::MAX as u64 {
        anyhow::bail!("Диск больше 2 ТБ — MBR не поддерживает, используй GPT.");
    }
    if plan.sector_size < 512 {
        anyhow::bail!(
            "Размер сектора {} байт не поддерживается для MBR (нужно ≥ 512)",
            plan.sector_size
        );
    }
    if total < 34 {
        anyhow::bail!("Диск слишком мал для MBR ({} секторов)", total);
    }
    // Префлайт: план должен целиком помещаться на диск (см. write_gpt).
    let disk_sectors = disk.size_bytes() / plan.sector_size.max(1);
    if plan.sector_size > 0 && disk_sectors < total {
        anyhow::bail!(
            "План рассчитан на {} секторов, а диск вмещает {} — запись отклонена (чужой план или изменился диск)",
            total, disk_sectors
        );
    }

    let mut mbr = vec![0u8; sector];
    // Disk signature (LBA0, offset 440) — просто уникальное значение.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() as u64;
    let sig = (guid_bytes(now).get(0..4).unwrap()[..4]).try_into().unwrap_or([0u8; 4]);
    mbr[440..444].copy_from_slice(&sig);
    // Boot-код и таблица разделов нулевые (boot-сектор не нужен для диска данных).
    for (i, p) in plan.partitions.iter().enumerate() {
        let off = 446 + i * 16;
        mbr[off] = 0x00; // не активный
        mbr[off + 4] = 0x07; // NTFS/exFAT
        let chs = chs_encode(p.start_lba);
        mbr[off + 1..off + 4].copy_from_slice(&chs);
        let chs_end = chs_encode(p.end_lba);
        mbr[off + 5..off + 8].copy_from_slice(&chs_end);
        write_u32_le(&mut mbr, off + 8, p.start_lba as u32);
        let len = (p.end_lba - p.start_lba + 1).min(u32::MAX as u64) as u32;
        write_u32_le(&mut mbr, off + 12, len);
    }
    mbr[510] = 0x55;
    mbr[511] = 0xAA;
    disk.write_at(0, &mbr)?;

    // Конвертация GPT → MBR: затереть остатки старого GPT, чтобы Windows
    // однозначно определила стиль таблицы (заголовок/записи + backup).
    let zeros = vec![0u8; sector];
    for lba in 1..34u64 {
        if lba < total {
            disk.write_at(lba * sector as u64, &zeros)?;
        }
    }
    for lba in total.saturating_sub(33)..total {
        disk.write_at(lba * sector as u64, &zeros)?;
    }

    disk.sync()?;

    // Подтверждение перечитыванием: подпись + совпадение LBA первой записи.
    let mut back = vec![0u8; sector];
    disk.read_at(0, &mut back)
        .context("Перечитывание: не удалось прочитать MBR")?;
    if back[510] != 0x55 || back[511] != 0xAA {
        bail!("Перечитывание: подпись MBR 55 AA не подтвердилась");
    }
    if let Some(p) = plan.partitions.first() {
        let d_start = u32::from_le_bytes(back[454..458].try_into().unwrap()) as u64;
        if d_start != p.start_lba {
            bail!(
                "Перечитывание: LBA первой записи MBR ({d_start}) не совпадает с планом ({})",
                p.start_lba
            );
        }
    }
    Ok(())
}

/// CHS-кодирование LBA для записи MBR (современные ОС читают LBA-поля,
/// CHS пишется по стандартной геометрии 255 головок × 63 сектора).
fn chs_encode(lba: u64) -> [u8; 3] {
    const HEADS: u64 = 255;
    const SPT: u64 = 63;
    let cyl = lba / (HEADS * SPT);
    if cyl > 1023 {
        return [0xFE, 0xFF, 0xFF];
    }
    let rem = lba % (HEADS * SPT);
    let head = rem / SPT;
    let sect = rem % SPT + 1;
    [
        head as u8,
        (sect as u8) | (((cyl >> 8) as u8) << 6),
        (cyl & 0xFF) as u8,
    ]
}

/// Генератор скрипта для parted (Linux) — альтернатива встроенному GPT writer.
/// Полезен, если хочешь проверить план внешними утилитами.
pub fn generate_parted_script(plan: &PartitionPlan) -> String {
    let mut s = String::new();
    s.push_str(&format!("mklabel {}\n", plan.table_type.to_lowercase()));
    for p in &plan.partitions {
        let start_b = p.start_lba * plan.sector_size;
        let end_b = (p.end_lba + 1) * plan.sector_size - 1;
        s.push_str(&format!(
            "mkpart {} {}B {}B\n",
            p.label, start_b, end_b
        ));
    }
    s
}

/// Генератор скрипта для diskpart (Windows).
pub fn generate_diskpart_script(plan: &PartitionPlan, disk_number: u32) -> String {
    let mut s = String::new();
    s.push_str(&format!("select disk {}\n", disk_number));
    s.push_str("clean\n");
    s.push_str(&format!("convert {}\n", plan.table_type.to_lowercase()));
    for p in &plan.partitions {
        let offset_mib = (p.start_lba * plan.sector_size) / (1024 * 1024);
        // Пустая метка = том без имени (R34)
        if p.label.is_empty() {
            s.push_str(&format!(
                "create partition primary offset={} size={}\n",
                offset_mib, p.size_mib
            ));
        } else {
            s.push_str(&format!(
                "create partition primary offset={} size={} label={}\n",
                offset_mib, p.size_mib, p.label
            ));
        }
    }
    s.push_str("list partition\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::{FileDisk, DiskIO};
    use crate::planner;
    use crate::scanner::{ScanAction, ScanReport};
    use std::fs::File;

    /// R30: GPT-запись подтверждается перечитыванием — подписи на диске.
    #[test]
    fn r30_write_gpt_roundtrip() {
        let p = std::env::temp_dir().join(format!("bs_gpt_test_{}.img", std::process::id()));
        let sz = 1_000_000_000u64;
        {
            let f = File::create(&p).unwrap();
            f.set_len(sz).unwrap();
        }
        let mut d = FileDisk::open(&p, false, 512).unwrap();
        let mut rep = ScanReport::new(p.to_string_lossy().to_string(), sz, 512, ScanAction::Ignore);
        rep.scanned_sectors = rep.total_sectors;
        rep.complete = true;
        rep.bad_sectors = vec![100_000];
        rep.finalize_ranges();
        let plan = planner::build_plan(&rep, 16 * 1_000_000, 100 * 1_000_000, 1024 * 1024);
        assert!(!plan.partitions.is_empty());
        write_gpt(&mut d, &plan).unwrap();

        let mut d2 = FileDisk::open(&p, true, 512).unwrap();
        let mut mbr = vec![0u8; 512];
        let mut gpt = vec![0u8; 512];
        assert_eq!(d2.read_at(0, &mut mbr).unwrap(), 512);
        assert_eq!(d2.read_at(512, &mut gpt).unwrap(), 512);
        assert_eq!(&gpt[0..8], b"EFI PART", "GPT-заголовок на месте");
        assert_eq!(mbr[510], 0x55);
        assert_eq!(mbr[511], 0xAA, "Protective MBR подписан");
        // резервная копия заголовка в конце диска
        let mut bhdr = vec![0u8; 512];
        let last_lba = sz / 512 - 1;
        assert_eq!(d2.read_at(last_lba * 512, &mut bhdr).unwrap(), 512);
        assert_eq!(&bhdr[0..8], b"EFI PART", "backup-заголовок на месте");
        // не-GPT до записи
        let p2 = std::env::temp_dir().join(format!("bs_empty_{}.img", std::process::id()));
        {
            let f = File::create(&p2).unwrap();
            f.set_len(sz).unwrap();
        }
        let mut e = vec![0u8; 512];
        let mut d3 = FileDisk::open(&p2, true, 512).unwrap();
        d3.read_at(512, &mut e).unwrap();
        assert_ne!(&e[0..8], b"EFI PART");
        std::fs::remove_file(&p).ok();
        std::fs::remove_file(&p2).ok();
    }

    /// R32: MBR-запись подтверждается перечитыванием и затирает старый GPT.
    #[test]
    fn r32_write_mbr_roundtrip() {
        let p = std::env::temp_dir().join(format!("bs_mbr_test_{}.img", std::process::id()));
        let sz = 1_000_000_000u64;
        {
            let f = File::create(&p).unwrap();
            f.set_len(sz).unwrap();
        }
        let mut d = FileDisk::open(&p, false, 512).unwrap();
        let mut rep = ScanReport::new(p.to_string_lossy().to_string(), sz, 512, ScanAction::Ignore);
        rep.scanned_sectors = rep.total_sectors;
        rep.complete = true;
        rep.bad_sectors = vec![100_000];
        rep.finalize_ranges();
        let mut plan = planner::build_plan(&rep, 16 * 1_000_000, 100 * 1_000_000, 1024 * 1024);
        plan.table_type = "MBR".into();
        assert!(plan.partitions.len() <= 4);
        write_mbr(&mut d, &plan).unwrap();

        let mut d2 = FileDisk::open(&p, true, 512).unwrap();
        let mut mbr = vec![0u8; 512];
        let mut gpt = vec![0u8; 512];
        d2.read_at(0, &mut mbr).unwrap();
        d2.read_at(512, &mut gpt).unwrap();
        assert_eq!(mbr[510], 0x55);
        assert_eq!(mbr[511], 0xAA);
        assert_eq!(mbr[450], 0x07, "первая запись: тип NTFS");
        assert_ne!(&gpt[0..8], b"EFI PART", "старый GPT затёрт");
        let start = u32::from_le_bytes(mbr[454..458].try_into().unwrap()) as u64;
        assert_eq!(start, plan.partitions[0].start_lba, "LBA первой записи совпадает с планом");
        std::fs::remove_file(&p).ok();
    }

    /// R34: пустая метка = том без имени в скрипте diskpart.
    #[test]
    fn r34_diskpart_empty_label() {
        let p = std::env::temp_dir().join(format!("bs_dpl_{}.img", std::process::id()));
        let sz = 1_000_000_000u64;
        {
            let f = File::create(&p).unwrap();
            f.set_len(sz).unwrap();
        }
        let mut rep = ScanReport::new(p.to_string_lossy().to_string(), sz, 512, ScanAction::Ignore);
        rep.scanned_sectors = rep.total_sectors;
        rep.complete = true;
        rep.finalize_ranges();
        let mut plan = planner::build_plan(&rep, 1_000_000, 100 * 1_000_000, 1024 * 1024);
        if let Some(first) = plan.partitions.first_mut() {
            first.label = String::new();
        }
        let script = generate_diskpart_script(&plan, 3);
        for line in script.lines() {
            if line.starts_with("create partition") {
                assert!(!line.contains("label="), "пустая метка не должна давать label=: {line}");
                break;
            }
        }
        std::fs::remove_file(&p).ok();
    }

    /// MBR отклоняет больше 4 разделов.
    #[test]
    fn r32_write_mbr_rejects_five() {
        let p = std::env::temp_dir().join(format!("bs_mbr5_{}.img", std::process::id()));
        let sz = 1_000_000_000u64;
        {
            let f = File::create(&p).unwrap();
            f.set_len(sz).unwrap();
        }
        let mut d = FileDisk::open(&p, false, 512).unwrap();
        let mut rep = ScanReport::new(p.to_string_lossy().to_string(), sz, 512, ScanAction::Ignore);
        rep.scanned_sectors = rep.total_sectors;
        rep.complete = true;
        // 5 битых зон далеко друг от друга → 5 разделов
        for i in 0..5u64 {
            rep.bad_sectors.push(100_000 + i * 150_000);
        }
        rep.finalize_ranges();
        let mut plan = planner::build_plan(&rep, 1_000_000, 1_000_000, 1024 * 1024);
        plan.table_type = "MBR".into();
        if plan.partitions.len() > 4 {
            assert!(write_mbr(&mut d, &plan).is_err());
        }
        std::fs::remove_file(&p).ok();
    }
}

#[cfg(test)]
mod r51_tests {
    use super::*;
    use crate::disk::{mock::MockDisk, FileDisk};
    use crate::planner;
    use crate::scanner::{ScanAction, ScanReport};

    fn file_image(tag: &str, bytes: u64) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("bs51_{}_{}.img", tag, std::process::id()));
        let f = std::fs::File::create(&p).unwrap();
        f.set_len(bytes).unwrap();
        p
    }

    fn plan_for(total: u64, sector: u64, bad: Vec<u64>) -> PartitionPlan {
        let mut r = ScanReport::new("img".into(), total * sector, sector, ScanAction::Ignore);
        r.total_sectors = total;
        r.bad_sectors = bad;
        r.finalize_ranges();
        planner::build_plan(&r, 4 * 1024 * 1024, 4 * 1024 * 1024, 1024 * 1024)
    }

    /// R51: GPT на 4Kn-диске (сектор 4096) — динамические first/last usable,
    /// резервный заголовок на месте, верификация перечитыванием проходит.
    #[test]
    fn gpt_4kn_roundtrip_and_verify() {
        let sector = 4096u64;
        let total = 26_000u64; // ~105 МиБ
        let img = file_image("4kn", total * sector);
        let plan = plan_for(total, sector, vec![12_000]);
        assert!(!plan.partitions.is_empty());
        let mut d = FileDisk::open(&img, false, sector).unwrap();
        write_gpt(&mut d, &plan).unwrap();

        // Заголовок: first/last usable для 4Kn — 6 и total-6.
        let mut hdr = vec![0u8; sector as usize];
        d.read_at(sector, &mut hdr).unwrap();
        assert_eq!(&hdr[0..8], b"EFI PART");
        let first = u64::from_le_bytes(hdr[40..48].try_into().unwrap());
        let last = u64::from_le_bytes(hdr[48..56].try_into().unwrap());
        assert_eq!(first, 6, "4Kn: first usable = 6 (32 записи GPT занимают 4 сектора)");
        assert_eq!(last, total - 6);
        // Резервный заголовок и резервные записи на месте.
        let mut bhdr = vec![0u8; sector as usize];
        d.read_at((total - 1) * sector, &mut bhdr).unwrap();
        assert_eq!(&bhdr[0..8], b"EFI PART");
        let blba = u64::from_le_bytes(hdr[72..80].try_into().unwrap());
        assert_eq!(blba, 2);
        verify_gpt_on_disk(&mut d, &plan).unwrap();
        std::fs::remove_file(&img).ok();
    }

    /// R51: подделка резервного заголовка после записи ловится верификацией.
    #[test]
    fn gpt_tampered_backup_detected() {
        let sector = 512u64;
        let total = 200_000u64;
        let img = file_image("tamper", total * sector);
        let plan = plan_for(total, sector, vec![100_000]);
        let mut d = FileDisk::open(&img, false, sector).unwrap();
        write_gpt(&mut d, &plan).unwrap();
        verify_gpt_on_disk(&mut d, &plan).unwrap();
        // Портим байт в резервном заголовке (поле current LBA).
        let mut bad = vec![0xFFu8; 8];
        d.write_at((total - 1) * sector + 24, &bad).unwrap();
        let r = verify_gpt_on_disk(&mut d, &plan);
        assert!(r.is_err(), "подделанный backup-заголовок должен быть пойман");
        bad.fill(0x11);
        d.write_at((total - 1) * sector + 25, &bad).unwrap();
        assert!(verify_gpt_on_disk(&mut d, &plan).is_err(), "и вторая правка тоже");
        std::fs::remove_file(&img).ok();
    }

    /// R51: GPT на виртуальном 4 ТБ диске — без 32-битных переполнений.
    #[test]
    fn gpt_on_4tb_virtual_disk() {
        let sector = 512u64;
        let total = 7_814_037_167u64; // 4 ТБ в 512-байтных секторах
        let plan = plan_for(total, sector, vec![4_000_000_000]);
        let mut d = MockDisk::new(total * sector, sector);
        write_gpt(&mut d, &plan).unwrap();
        verify_gpt_on_disk(&mut d, &plan).unwrap();
        // Резервный заголовок физически в секторе total-1.
        let mut bhdr = vec![0u8; 512];
        d.read_at((total - 1) * 512, &mut bhdr).unwrap();
        assert_eq!(&bhdr[0..8], b"EFI PART");
        let last = u64::from_le_bytes(bhdr[48..56].try_into().unwrap());
        assert_eq!(last, total - 34);
    }

    /// R51: план от другого (большего) диска отклоняется ДО первой записи.
    #[test]
    fn plan_beyond_disk_rejected_before_writes() {
        let sector = 512u64;
        let real_total = 1_000_000u64;
        let mut plan = plan_for(real_total, sector, vec![500_000]);
        plan.total_sectors = 4_000_000; // «план с диска на 2 ГБ» на 500-МБ диск
        let mut d = MockDisk::new(real_total * sector, sector);
        let r = write_gpt(&mut d, &plan);
        assert!(r.is_err());
        assert_eq!(d.writes, 0, "ни одной записи не должно произойти");
        let r2 = write_mbr(&mut d, &plan);
        assert!(r2.is_err());
        assert_eq!(d.writes, 0);
    }

    /// R51: MBR на диске > 2 ТБ отклоняется (лимит таблицы), GPT — работает.
    #[test]
    fn mbr_rejected_over_2tb() {
        let sector = 512u64;
        let total = 7_814_037_167u64;
        let mut plan = plan_for(total, sector, vec![4_000_000_000]);
        plan.table_type = "MBR".into();
        let mut d = MockDisk::new(total * sector, sector);
        assert!(write_mbr(&mut d, &plan).is_err(), "MBR > 2 ТБ запрещён");
        plan.table_type = "GPT".into();
        assert!(write_gpt(&mut d, &plan).is_ok());
    }

    /// R51: крошечный диск (меньше 34 секторов) для MBR — чистая ошибка, не паника
    /// (раньше тут было переполнение total - 33).
    #[test]
    fn mbr_tiny_disk_clean_error() {
        let sector = 512u64;
        let total = 16u64; // 8 КиБ
        let img = file_image("tiny", total * sector);
        let mut plan = plan_for(total, sector, vec![]);
        plan.table_type = "MBR".into();
        // Планировщик на таком диске разделов не даст — подставим вручную.
        plan.partitions = vec![crate::planner::PlannedPartition {
            index: 1,
            start_lba: 34.min(total.saturating_sub(1)),
            end_lba: total - 1,
            size_bytes: (total - 2) * sector,
            size_mib: 0,
            label: "X".into(),
        }];
        let mut d = FileDisk::open(&img, false, sector).unwrap();
        let r = write_mbr(&mut d, &plan);
        assert!(r.is_err(), "MBR на 16 секторах должен вернуть Err без паники");
        std::fs::remove_file(&img).ok();
    }

    /// R51: GPT на крошечном диске — тоже чистая ошибка (нужно ≥ 2E+4 секторов).
    #[test]
    fn gpt_tiny_disk_clean_error() {
        let sector = 512u64;
        let total = 40u64;
        let img = file_image("tinygpt", total * sector);
        let mut plan = plan_for(total, sector, vec![]);
        plan.partitions = vec![crate::planner::PlannedPartition {
            index: 1,
            start_lba: 34,
            end_lba: total - 2,
            size_bytes: (total - 36) * sector,
            size_mib: 0,
            label: "X".into(),
        }];
        let mut d = FileDisk::open(&img, false, sector).unwrap();
        assert!(write_gpt(&mut d, &plan).is_err());
        std::fs::remove_file(&img).ok();
    }

    /// R51: сектор меньше 512 байт отклоняется до записи (сейчас mbr[510] паниковал бы).
    #[test]
    fn sector_too_small_rejected() {
        let plan = plan_for(1000, 200, vec![]);
        let mut d = MockDisk::new(1000 * 200, 200);
        assert!(write_gpt(&mut d, &plan).is_err());
        assert!(write_mbr(&mut d, &plan).is_err());
        assert_eq!(d.writes, 0);
    }
}

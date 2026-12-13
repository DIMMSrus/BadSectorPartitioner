//! Абстракция диска: файл-образ, блочное устройство Linux (/dev/sdX),
//! физический диск Windows (\\.\PhysicalDriveX).
//!
//! Идея заимствована у ddrescue / badblocks: работаем с сырым устройством,
//! а не с файловой системой, читаем большими чанками.

use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Трейт для чтения/записи диска по смещениям.
pub trait DiskIO {
    fn size_bytes(&self) -> u64;
    fn sector_size(&self) -> u64;
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize>;
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<()>;
    fn sync(&mut self) -> Result<()>;
    /// Есть ли устройство прямо сейчас. Сканер по этому отличает
    /// «сектор битый» от «диск физически отвалился».
    fn device_present(&self) -> bool {
        true
    }
}

/// Диск на основе файла: образ для тестов или сырое устройство.
pub struct FileDisk {
    pub path: PathBuf,
    file: File,
    size: u64,
    sector_size: u64,
}

impl FileDisk {
    pub fn open(path: &Path, read_only: bool, sector_size: u64) -> Result<Self> {
        let mut opts = OpenOptions::new();
        opts.read(true);
        if !read_only {
            opts.write(true);
        }
        let mut file = opts
            .open(path)
            .with_context(|| format!("Не удалось открыть диск {} (нужен root/admin?)", path.display()))?;

        // Размер: сначала metadata, потом seek в конец, потом blockdev (Linux).
        let mut size = file.metadata().map(|m| m.len()).unwrap_or(0);
        if size == 0 {
            if let Ok(end) = file.seek(SeekFrom::End(0)) {
                size = end;
            }
        }
        if size == 0 {
            // Linux: blockdev --getsize64 /dev/sdX
            if let Ok(out) = std::process::Command::new("blockdev")
                .arg("--getsize64")
                .arg(path)
                .output()
            {
                if out.status.success() {
                    if let Ok(s) = String::from_utf8(out.stdout) {
                        size = s.trim().parse().unwrap_or(0);
                    }
                }
            }
        }
        if size == 0 {
            // Windows: сырой диск не отдаёт размер через seek/metadata — только IOCTL.
            #[cfg(windows)]
            {
                use std::os::windows::io::AsRawHandle;
                size = crate::wininfo::disk_size_from_handle(file.as_raw_handle());
            }
        }
        if size == 0 {
            let hint = if cfg!(windows) {
                "Проверь, что диск подключён, и запусти программу от администратора."
            } else {
                "Для блочных устройств нужен Linux + root."
            };
            anyhow::bail!("Не удалось определить размер диска {}. {}", path.display(), hint);
        }
        // Вернуться в начало.
        let _ = file.seek(SeekFrom::Start(0));
        Ok(Self {
            path: path.to_path_buf(),
            file,
            size,
            sector_size,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl DiskIO for FileDisk {
    fn size_bytes(&self) -> u64 {
        self.size
    }
    fn sector_size(&self) -> u64 {
        self.sector_size
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read(buf).context("Ошибка чтения сектора")
    }
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<()> {
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.write_all(buf).context("Ошибка записи сектора")?;
        Ok(())
    }
    fn sync(&mut self) -> Result<()> {
        self.file.sync_all()?;
        Ok(())
    }
    fn device_present(&self) -> bool {
        #[cfg(windows)]
        {
            crate::wininfo::device_present(&self.path.to_string_lossy())
        }
        #[cfg(not(windows))]
        {
            self.path.exists()
        }
    }
}

/// Windows: заставить ОС перечитать таблицу разделов диска (после записи GPT).
/// Без этого «Управление дисками» и проводник показывают СТАРУЮ разметку
/// до перезагрузки — выглядит как «запись не сработала» (R30).
#[cfg(windows)]
pub fn refresh_partitions(path: &Path) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    // CTL_CODE(FILE_DEVICE_DISK, 0x50, METHOD_BUFFERED, FILE_ANY_ACCESS)
    const IOCTL_DISK_UPDATE_PROPERTIES: u32 = 0x0007_0050;
    let p = path.to_string_lossy().to_string();
    let pw: Vec<u16> = p.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = CreateFileW(
            pw.as_ptr(),
            (GENERIC_READ | GENERIC_WRITE) as u32,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h as isize == -1 {
            return false;
        }
        let mut ret = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_DISK_UPDATE_PROPERTIES,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut ret,
            std::ptr::null_mut(),
        );
        // UPDATE_DRIVE_SIZE: попросить ОС заново прочитать геометрию/объём —
        // вместе с UPDATE_PROPERTIES быстрее подхватывает новую таблицу (R32).
        const IOCTL_DISK_UPDATE_DRIVE_SIZE: u32 = 0x0007_0048;
        let ok2 = DeviceIoControl(
            h,
            IOCTL_DISK_UPDATE_DRIVE_SIZE,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut ret,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        ok != 0 || ok2 != 0
    }
}

/// Не-Windows: ОС перечитывает таблицу сама.
#[cfg(not(windows))]
pub fn refresh_partitions(_path: &Path) -> bool {
    true
}

/// Список дисков для подсказки пользователю.
pub fn list_disks() -> Vec<String> {
    let mut out = Vec::new();
    #[cfg(target_os = "linux")]
    {
        if let Ok(o) = std::process::Command::new("lsblk")
            .args(["-d", "-o", "NAME,SIZE,MODEL,SERIAL,TYPE"])
            .output()
        {
            if o.status.success() {
                out.push(String::from_utf8_lossy(&o.stdout).to_string());
            }
        }
        if out.is_empty() {
            // Fallback: /dev/sd*
            if let Ok(rd) = std::fs::read_dir("/dev") {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with("sd") || n.starts_with("nvme") || n.starts_with("hd") {
                        out.push(format!("/dev/{}", n));
                    }
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        for i in 0..16 {
            let p = format!(r"\\.\PhysicalDrive{}", i);
            if File::open(&p).is_ok() {
                out.push(p);
            }
        }
    }
    out
}

/// Проверка: смонтирован ли диск (Linux). Защита от разметки системного диска.
pub fn is_mounted_linux(disk_path: &Path) -> bool {
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let dev = disk_path.to_string_lossy();
    // /dev/sdb смонтирован, если есть /dev/sdb1, /dev/sdb2 и т.д.
    for line in mounts.lines() {
        let first = line.split_whitespace().next().unwrap_or("");
        if first.starts_with(dev.as_ref()) && first.len() > dev.len() {
            return true;
        }
        if first == dev.as_ref() {
            return true;
        }
    }
    false
}

/// Парсинг симуляции битых секторов: "1000-1010,5000,9000-9005"
pub fn parse_simulate_bad(s: &str) -> Result<Vec<(u64, u64)>> {
    let mut v = Vec::new();
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((a, b)) = part.split_once('-') {
            let start: u64 = a.trim().parse()?;
            let end: u64 = b.trim().parse()?;
            if end < start {
                anyhow::bail!("Диапазон \"{part}\": конец меньше начала");
            }
            v.push((start, end));
        } else {
            let n: u64 = part.parse()?;
            v.push((n, n));
        }
    }
    Ok(v)
}

pub fn is_simulated_bad(lba: u64, ranges: &[(u64, u64)]) -> bool {
    ranges.iter().any(|(a, b)| lba >= *a && lba <= *b)
}

#[cfg(test)]
pub(crate) mod mock {
    //! Виртуальный диск в памяти для тестов: размер любой (хоть 4 ТБ),
    //! данные хранятся только для реально записанных секторов.
    use crate::disk::DiskIO;
    use anyhow::Result;
    use std::collections::HashMap;

    pub struct MockDisk {
        pub size: u64,
        pub sector_size: u64,
        blocks: HashMap<u64, Vec<u8>>,
        /// Счётчик операций записи (для проверки «до первой записи»).
        pub writes: usize,
        /// Если задано — записи с этого LBA и дальше возвращают ошибку.
        pub fail_writes_from_lba: Option<u64>,
    }

    impl MockDisk {
        pub fn new(size: u64, sector_size: u64) -> Self {
            Self {
                size,
                sector_size,
                blocks: HashMap::new(),
                writes: 0,
                fail_writes_from_lba: None,
            }
        }

    }

    impl DiskIO for MockDisk {
        fn size_bytes(&self) -> u64 {
            self.size
        }
        fn sector_size(&self) -> u64 {
            self.sector_size
        }
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
            let ss = self.sector_size.max(1) as usize;
            let first = (offset / ss as u64) as usize;
            let n = buf.len().div_ceil(ss);
            let total_len = buf.len();
            for i in 0..n {
                let lba = first + i;
                let end = ((i + 1) * ss).min(total_len);
                let dst = &mut buf[i * ss..end];
                match self.blocks.get(&(lba as u64)) {
                    Some(v) => dst.copy_from_slice(&v[..dst.len()]),
                    None => dst.fill(0),
                }
            }
            Ok(buf.len())
        }
        fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<()> {
            self.writes += 1;
            let ss = self.sector_size.max(1) as usize;
            if let Some(from) = self.fail_writes_from_lba {
                if offset / ss as u64 >= from {
                    anyhow::bail!("имитация сбоя записи на LBA {}", offset / ss as u64);
                }
            }
            let first = (offset / ss as u64) as usize;
            let n = buf.len().div_ceil(ss);
            for i in 0..n {
                let src = &buf[i * ss..((i + 1) * ss).min(buf.len())];
                let mut block = vec![0u8; ss];
                block[..src.len()].copy_from_slice(src);
                self.blocks.insert((first + i) as u64, block);
            }
            Ok(())
        }
        fn sync(&mut self) -> Result<()> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R51: неверные диапазоны симуляции отклоняются понятной ошибкой, а не
    /// молча создают пустой диапазон.
    #[test]
    fn parse_simulate_bad_rejects_inverted_range() {
        assert!(parse_simulate_bad("500-100").is_err());
        assert!(parse_simulate_bad("100-500,700-200").is_err());
        assert!(parse_simulate_bad("").is_ok());
        assert_eq!(parse_simulate_bad("1000-1010,500").unwrap().len(), 2);
        assert_eq!(parse_simulate_bad("42").unwrap(), vec![(42u64, 42u64)]);
    }
}

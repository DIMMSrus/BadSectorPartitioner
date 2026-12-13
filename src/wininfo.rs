//! Информация о дисках и правах: нужна GUI.
//!
//! Windows: физические диски \\\\.\\PhysicalDriveN, модель через
//! IOCTL_STORAGE_QUERY_PROPERTY, системный диск — по букве Windows.
//! Linux (для разработки/тестов): /sys/block + /proc/mounts.

/// Строки UTF-16 с нулём на конце для WinAPI.
#[cfg(windows)]
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[derive(Debug, Clone)]
pub struct DriveInfo {
    /// Номер диска (0 = PhysicalDrive0); для файлов-образов — u32::MAX.
    pub number: u32,
    /// Путь: \\.\PhysicalDriveN / /dev/sdX / путь к файлу-образу.
    pub path: String,
    pub size: u64,
    pub model: String,
    pub removable: bool,
    /// Диск, на котором стоит система (трогать нельзя).
    pub system: bool,
    /// Удаётся ли открыть для чтения.
    pub access: bool,
    /// Это файл-образ (для тестов), а не физический диск.
    pub is_file: bool,
    /// Буквы томов этого диска (Windows): "C:" или "D:, E:". Пусто — нет томов/не Linux.
    pub letters: String,
    /// Серийный номер диска (Windows, из IOCTL_STORAGE_QUERY_PROPERTY).
    /// Стабилен при смене порта/переходника — основа привязки чекпоинтов.
    pub serial: String,
    /// Настоящая модель диска из SAT-IDENTIFY (опрос самого диска через мост).
    /// Пусто — мост без SAT или зондирование не проводилось. `model` при этом —
    /// строка дескриптора, часто самого моста («WD G HM321External» у SAMSUNG).
    pub real_model: String,
    /// Линия ATA за USB-мостом (R36, из SAT-идентификации): Some(true)=Serial ATA,
    /// Some(false)=PATA/IDE, None — нет данных (обычные флешки и непробованные диски).
    pub sat_sata: Option<bool>,
    /// Тип шины (STORAGE_BUS_TYPE из IOCTL_STORAGE_QUERY_PROPERTY):
    /// 7 = USB, 11 = SATA, 17 = NVMe, 2 = ATAPI(IDE), 14/15 = виртуальный, 0 = неизвестно.
    pub bus_type: u32,
    /// Разметка диска (разделы и свободное место) для отображения в стиле «Управления дисками».
    pub layout: Option<DiskLayout>,
}

/// Один раздел (или логический диск) на физическом диске.
#[derive(Debug, Clone, Default)]
pub struct PartitionRow {
    /// Смещение раздела от начала диска, байт.
    pub offset: u64,
    /// Длина раздела, байт.
    pub length: u64,
    /// Номер раздела по данным ОС (если известен).
    pub number: Option<u32>,
    /// Тип раздела по-русски: «Основной раздел», «Система (EFI)», «Служебный (MSR)» и т.п.
    pub type_ru: String,
    /// Тип раздела по-английски (R48): «Primary partition», «EFI System», «Microsoft reserved»…
    pub type_en: String,
    /// Буквы томов, лежащих в этом разделе («C:»).
    pub letters: Vec<String>,
    /// Метка тома (если есть).
    pub label: Option<String>,
    /// Файловая система (NTFS, FAT32, exFAT...).
    pub fs: Option<String>,
    /// Признаки из «Управления дисками»: Система / Загрузка / Файл подкачки / Активен...
    pub tags: Vec<String>,
    /// Флаг «Активен» из MBR (используется при сопоставлении томов).
    pub boot_active: bool,
    /// Служебный раздел (MSR, Recovery, OEM) — рисуется приглушённо.
    pub service: bool,
}

/// Разметка диска: стиль таблицы (GPT/MBR) и список разделов (без промежутков —
/// свободное место между разделами вычисляется при отрисовке).
#[derive(Debug, Clone, Default)]
pub struct DiskLayout {
    /// "GPT" / "MBR", если удалось определить.
    pub style: Option<&'static str>,
    /// Разделы, отсортированные по смещению.
    pub parts: Vec<PartitionRow>,
}

impl DiskLayout {
    /// Сегменты разметки (разделы + свободные промежутки) в порядке следования.
    /// Промежутки меньше `min_gap` не выдаются (это обычно выравнивание 1 МиБ).
    pub fn segments(&self, disk_size: u64, min_gap: u64) -> Vec<(u64, u64, Option<&PartitionRow>)> {
        let mut segs: Vec<(u64, u64, Option<&PartitionRow>)> = Vec::new();
        let mut cur = 0u64;
        for p in &self.parts {
            if p.offset > cur && p.offset - cur >= min_gap {
                segs.push((cur, p.offset - cur, None));
            } else if p.offset > cur {
                // промежуток меньше min_gap — просто игнорируем (обычно выравнивание)
            }
            segs.push((p.offset, p.length, Some(p)));
            cur = p.offset.saturating_add(p.length);
        }
        if disk_size > cur && disk_size - cur >= min_gap {
            segs.push((cur, disk_size - cur, None));
        }
        segs
    }
}

/// Название типа раздела MBR по-русски. Возвращает (название, служебный?).
#[cfg_attr(not(windows), allow(dead_code))] // вызовы за cfg(windows)
fn mbr_type_name(t: u8) -> (&'static str, &'static str, bool) {
    match t {
        0x01 | 0x04 | 0x06 => ("Основной раздел", "Primary partition", false),
        0x07 => ("Основной раздел", "Primary partition", false),
        0x0B | 0x0C => ("Основной раздел", "Primary partition", false),
        0x0E => ("Основной раздел", "Primary partition", false),
        0x11 | 0x14 => ("Скрытый FAT", "Hidden FAT", true),
        0x12 => ("Служебный (OEM)", "Service (OEM)", true),
        0x17 => ("Скрытый NTFS", "Hidden NTFS", true),
        0x1B | 0x1C => ("Скрытый FAT32", "Hidden FAT32", true),
        0x27 => ("Раздел восстановления", "Recovery partition", true),
        0x82 => ("Linux swap", "Linux swap", false),
        0x83 => ("Linux", "Linux", false),
        0x8E => ("Linux LVM", "Linux LVM", false),
        0xDE => ("Служебный (OEM)", "Service (OEM)", true),
        _ => ("Раздел данных", "Data partition", false),
    }
}

/// Название типа раздела GPT по-русски. Возвращает (название, служебный?).
#[cfg_attr(not(windows), allow(dead_code))] // вызовы за cfg(windows)
fn gpt_type_name(guid: &str) -> (&'static str, &'static str, bool) {
    match guid {
        "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" => ("Система (EFI)", "EFI System", false),
        "e3c9e316-0b5c-4db8-817d-f92df00215ae" => ("Служебный (MSR)", "Microsoft reserved", true),
        "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7" => ("Основной раздел", "Basic data", false),
        "de94bba4-06d1-4d40-a16a-bfd50179d6ac" => ("Раздел восстановления", "Recovery partition", true),
        "21686148-6449-6e6d-844e-565d5831a5c3" => ("Раздел BIOS-загрузки", "BIOS boot partition", true),
        "0fc63daf-8483-4772-8e79-3d69d8477de4" => ("Linux", "Linux", false),
        "0657fd6d-a4ab-43c4-84e5-0933c84b4f4f" => ("Linux swap", "Linux swap", false),
        "e6d6d379-f507-44c2-a23c-238f2a3df928" => ("Служебный (LDM)", "Service (LDM)", true),
        "5808c8aa-7e63-4dbf-a23d-9c8c9a4bc983" => ("Служебный (LDM)", "Service (LDM)", true),
        _ => ("Раздел данных", "Data partition", false),
    }
}

/// GPT GUID из 16 байт в стандартном текстовом виде.
#[cfg_attr(not(windows), allow(dead_code))] // вызовы за cfg(windows)
fn fmt_guid(b: &[u8]) -> String {
    if b.len() < 16 {
        return String::new();
    }
    let d1 = u32::from_le_bytes(b[0..4].try_into().unwrap());
    let d2 = u16::from_le_bytes(b[4..6].try_into().unwrap());
    let d3 = u16::from_le_bytes(b[6..8].try_into().unwrap());
    let h = |x: &[u8]| -> String { x.iter().map(|c| format!("{c:02x}")).collect() };
    format!("{d1:08x}-{d2:04x}-{d3:04x}-{}-{}", h(&b[8..10]), h(&b[10..16]))
}

impl DriveInfo {
    pub fn size_mib(&self) -> u64 {
        self.size / (1024 * 1024)
    }

    /// Модель для показа пользователю: настоящая (SAT-IDENTIFY), если известна,
    /// иначе строка дескриптора (которая может оказаться именем моста).
    pub fn display_model(&self) -> &str {
        let r = self.real_model.trim();
        if r.is_empty() {
            self.model.trim()
        } else {
            r
        }
    }
}

/// Запущен ли процесс с правами администратора (root).
pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::Security::{
            GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        unsafe {
            let mut token: windows_sys::Win32::Foundation::HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elev: TOKEN_ELEVATION = std::mem::zeroed();
            let mut ret = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elev as *mut _ as *mut _,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret,
            );
            CloseHandle(token);
            ok != 0 && elev.TokenIsElevated != 0
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata("/proc/self").map(|m| m.uid() == 0).unwrap_or(false)
    }
    #[cfg(not(any(windows, unix)))]
    {
        false
    }
}

/// Перезапустить эту же программу от имени администратора (Windows).
#[cfg(windows)]
pub fn relaunch_elevated() -> anyhow::Result<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let exe = std::env::current_exe()?;
    let exe_w = w(&exe.to_string_lossy());
    let verb = w("runas");
    unsafe {
        let rc = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            exe_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        ) as isize;
        if rc <= 32 {
            anyhow::bail!("Не удалось перезапустить от администратора (код {})", rc);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn relaunch_elevated() -> anyhow::Result<()> {
    anyhow::bail!("Перезапуск от root доступен только на Windows")
}

/// Номер диска, на котором стоит система (Windows). None — если не удалось узнать.
#[cfg(windows)]
fn system_disk_number() -> Option<u32> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER,
    };
    unsafe {
        // C:\Windows -> "\\.\C:"
        let mut buf = [0u16; 300];
        let n = windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW(
            buf.as_mut_ptr() as *mut _,
            buf.len() as u32,
        );
        if n == 0 {
            return None;
        }
        let letter = buf[0] as u8;
        if !(b'a'..=b'z').contains(&letter) && !(b'A'..=b'Z').contains(&letter) {
            return None;
        }
        let vol = format!(r"\\.\{}:", letter as char);
        let vol_w = w(&vol);
        let h = CreateFileW(
            vol_w.as_ptr(),
            0, // без прав — только запрос свойств
            windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ
                | windows_sys::Win32::Storage::FileSystem::FILE_SHARE_WRITE
                | windows_sys::Win32::Storage::FileSystem::FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h as isize == -1 {
            return None;
        }
        let mut num: STORAGE_DEVICE_NUMBER = std::mem::zeroed();
        let mut ret = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            std::ptr::null(),
            0,
            &mut num as *mut _ as *mut _,
            std::mem::size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            &mut ret,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        if ok == 0 {
            None
        } else {
            Some(num.DeviceNumber)
        }
    }
}

/// Модель, серийный номер и признак съёмного/USB носителя (Windows; работает и без прав
/// администратора, т.к. IOCTL_STORAGE_QUERY_PROPERTY имеет FILE_ANY_ACCESS при dwDesiredAccess = 0).
#[cfg(windows)]
fn storage_descriptor(path: &str) -> (String, bool, String, u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, StorageDeviceProperty,
        STORAGE_PROPERTY_QUERY,
    };
    let path_w = w(path);
    unsafe {
        let h = CreateFileW(
            path_w.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h as isize == -1 {
            return (String::new(), false, String::new(), 0);
        }
        let mut query: STORAGE_PROPERTY_QUERY = std::mem::zeroed();
        query.PropertyId = StorageDeviceProperty as i32;
        query.QueryType = PropertyStandardQuery as i32;
        let mut buf = vec![0u8; 1024];
        let mut ret = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &query as *const _ as *const _,
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            buf.as_mut_ptr() as *mut _,
            buf.len() as u32,
            &mut ret,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        let got = (ret as usize).min(buf.len());
        if ok == 0 || got < 32 {
            return (String::new(), false, String::new(), 0);
        }
        // Точная раскладка STORAGE_DEVICE_DESCRIPTOR из winioctl.h:
        // 0..4 Version, 4..8 Size, 8 DeviceType, 9 DeviceTypeModifier,
        // 10 RemovableMedia, 11 CommandQueueing,
        // 12..16 VendorIdOffset, 16..20 ProductIdOffset,
        // 20..24 ProductRevisionOffset, 24..28 SerialNumberOffset, 28..32 BusType (7 = USB).
        let rem_media = buf[10] != 0;
        let vendor_off = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize;
        let product_off = u32::from_le_bytes([buf[16], buf[17], buf[18], buf[19]]) as usize;
        let serial_off = u32::from_le_bytes([buf[24], buf[25], buf[26], buf[27]]) as usize;
        let bus_type = u32::from_le_bytes([buf[28], buf[29], buf[30], buf[31]]);
        let removable = rem_media || bus_type == 7;

        let vendor = if vendor_off > 0 && vendor_off < got {
            read_cstr(&buf[vendor_off..got]).trim().to_string()
        } else {
            String::new()
        };
        let product = if product_off > 0 && product_off < got {
            read_cstr(&buf[product_off..got]).trim().to_string()
        } else {
            String::new()
        };
        let serial = if serial_off > 0 && serial_off < got {
            read_cstr(&buf[serial_off..got]).trim().to_string()
        } else {
            String::new()
        };
        let raw_model = if vendor.is_empty() || vendor.eq_ignore_ascii_case("ata") {
            product
        } else if product.is_empty() {
            vendor
        } else if product.to_ascii_lowercase().starts_with(&vendor.to_ascii_lowercase()) {
            product
        } else {
            format!("{vendor} {product}")
        };
        let clean_model = raw_model.split_whitespace().collect::<Vec<_>>().join(" ");
        (clean_model, removable, serial, bus_type)
    }
}

#[cfg(windows)]
fn read_cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).to_string()
}

/// Есть ли диск/файл прямо сейчас (Windows): короткий probe без прав.
/// Ошибка2 (файл не найден) = устройства нет; ошибка5 = диск есть, прав нет.
#[cfg(windows)]
pub fn device_present(path: &str) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    let path_w = w(path);
    unsafe {
        let h = CreateFileW(
            path_w.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h as isize != -1 {
            CloseHandle(h);
            true
        } else {
            GetLastError() != 2
        }
    }
}

/// Размер диска через IOCTL (Windows): работает и без прав администратора,
/// потому что IOCTL_DISK_GET_DRIVE_GEOMETRY_EX — FILE_ANY_ACCESS.
/// seek/ metadata на сыром диске возвращают 0, поэтому это единственный надёжный способ.
#[cfg(windows)]
pub fn disk_size_from_handle(h: std::os::windows::io::RawHandle) -> u64 {
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::IOCTL_DISK_GET_DRIVE_GEOMETRY_EX;
    unsafe {
        // DISK_GEOMETRY_EX: Geometry(24) + DiskSize(i64 @24) + данные.
        let mut buf = [0u8; 256];
        let mut ret = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
            std::ptr::null(),
            0,
            buf.as_mut_ptr() as *mut _,
            buf.len() as u32,
            &mut ret,
            std::ptr::null_mut(),
        );
        if ok == 0 || (ret as usize) < 32 {
            return 0;
        }
        let mut sz = [0u8; 8];
        sz.copy_from_slice(&buf[24..32]);
        let n = i64::from_le_bytes(sz);
        if n <= 0 {
            0
        } else {
            n as u64
        }
    }
}

/// Буквы дисков (Windows): {"C:" → PhysicalDrive0, ...} через тома и
/// IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS. Работает без администратора.
#[cfg(windows)]
fn drive_letters_map() -> std::collections::HashMap<u32, String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    // CTL_CODE(FILE_DEVICE_VOLUME, 0, METHOD_BUFFERED, FILE_ANY_ACCESS)
    const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DiskExtent {
        disk_number: u32,
        _reserved: u32,
        starting_offset: i64,
        extent_length: i64,
    }
    #[repr(C)]
    struct DiskExtents {
        number: u32,
        // выравнивание по 8 вставляет 4 байта padding — как в winioctl.h
        extents: [DiskExtent; 16],
    }

    let mut out: std::collections::HashMap<u32, String> = std::collections::HashMap::new();

    // Логические диски: "C:\", "D:\"...
    let mut buf = [0u16; 512];
    let n = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr())
    };
    if n == 0 || n as usize >= buf.len() {
        return out;
    }
    let mut pos = 0usize;
    while pos < buf.len() && buf[pos] != 0 {
        // строка вида "C:\" — берём до нулевого
        let end = buf[pos..]
            .iter()
            .position(|&c| c == 0)
            .map(|p| pos + p)
            .unwrap_or(buf.len());
        let entry: String = buf[pos..end].iter().filter_map(|&c| char::from_u32(c as u32)).collect();
        pos = end + 1;
        let Some(letter) = entry.chars().next() else { continue };
        if !letter.is_ascii_alphabetic() {
            continue;
        }
        let vol = format!(r"\\.\{}:", letter.to_ascii_uppercase());
        let vol_w = w(&vol);
        unsafe {
            let h = CreateFileW(
                vol_w.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if h as isize == -1 {
                continue;
            }
            let mut ext: DiskExtents = std::mem::zeroed();
            let mut ret = 0u32;
            let ok = DeviceIoControl(
                h,
                IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
                std::ptr::null(),
                0,
                &mut ext as *mut _ as *mut _,
                std::mem::size_of::<DiskExtents>() as u32,
                &mut ret,
                std::ptr::null_mut(),
            );
            CloseHandle(h);
            if ok == 0 {
                continue;
            }
            let count = (ext.number as usize).min(ext.extents.len());
            for e in ext.extents[..count].iter() {
                out.entry(e.disk_number)
                    .or_default()
                    .push_str(&format!("{}, ", letter.to_ascii_uppercase()));
            }
        }
    }
    // "C:, D:" — убрать последнюю запятую с пробелом
    for v in out.values_mut() {
        if v.ends_with(", ") {
            v.pop();
            v.pop();
        }
    }
    out
}

/// Сведения о логическом диске: экстенты на физических дисках, метка, ФС, признаки.
#[cfg(windows)]
struct VolumeEntry {
    letters: Vec<String>,
    label: Option<String>,
    fs: Option<String>,
    tags: Vec<String>,
    /// (номер физического диска, смещение, длина).
    extents: Vec<(u32, u64, u64)>,
}

/// Собрать сведения о всех логических дисках (буквы, метки, ФС, признаки, экстенты).
#[cfg(windows)]
fn collect_volume_entries() -> Vec<VolumeEntry> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileAttributesW, GetLogicalDriveStringsW, GetVolumeInformationW,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    // CTL_CODE(FILE_DEVICE_VOLUME, 0, METHOD_BUFFERED, FILE_ANY_ACCESS)
    const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;
    const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DiskExtent {
        disk_number: u32,
        _reserved: u32,
        starting_offset: i64,
        extent_length: i64,
    }
    #[repr(C)]
    struct DiskExtents {
        number: u32,
        extents: [DiskExtent; 16],
    }

    let mut out: Vec<VolumeEntry> = Vec::new();
    let mut lbuf = [0u16; 512];
    unsafe {
        let n = GetLogicalDriveStringsW(lbuf.len() as u32, lbuf.as_mut_ptr());
        if n == 0 || n as usize >= lbuf.len() {
            return out;
        }
        let mut pos = 0usize;
        while pos < lbuf.len() && lbuf[pos] != 0 {
            let end = lbuf[pos..]
                .iter()
                .position(|&c| c == 0)
                .map(|p| pos + p)
                .unwrap_or(lbuf.len());
            let entry: String =
                lbuf[pos..end].iter().filter_map(|&c| char::from_u32(c as u32)).collect();
            pos = end + 1;
            let Some(letter) = entry.chars().next() else { continue };
            if !letter.is_ascii_alphabetic() {
                continue;
            }
            let vol = format!(r"\\.\{}:", letter.to_ascii_uppercase());
            let vol_w = w(&vol);
            let vh = CreateFileW(
                vol_w.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if vh as isize == -1 {
                continue;
            }
            let mut ext: DiskExtents = std::mem::zeroed();
            let mut vret = 0u32;
            let vok = DeviceIoControl(
                vh,
                IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
                std::ptr::null(),
                0,
                &mut ext as *mut _ as *mut _,
                std::mem::size_of::<DiskExtents>() as u32,
                &mut vret,
                std::ptr::null_mut(),
            );
            CloseHandle(vh);
            if vok == 0 {
                continue;
            }
            // Метка, ФС и признаки раздела из «Управления дисками».
            let root = format!("{}:\\", letter.to_ascii_uppercase());
            let root_w = w(&root);
            let mut vname = [0u16; 262];
            let mut fsname = [0u16; 262];
            let got_vol = GetVolumeInformationW(
                root_w.as_ptr(),
                vname.as_mut_ptr(),
                260,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fsname.as_mut_ptr(),
                260,
            ) != 0;
            let (label, fs) = if got_vol {
                let ve = vname.iter().position(|&c| c == 0).unwrap_or(0);
                let fe = fsname.iter().position(|&c| c == 0).unwrap_or(0);
                let vn = String::from_utf16_lossy(&vname[..ve]).trim().to_string();
                let fsx = String::from_utf16_lossy(&fsname[..fe]).trim().to_string();
                (Some(vn).filter(|s| !s.is_empty()), Some(fsx).filter(|s| !s.is_empty()))
            } else {
                (None, None)
            };
            let mut tags: Vec<String> = Vec::new();
            let pagefile = format!("{}pagefile.sys", root);
            let hiberfil = format!("{}hiberfil.sys", root);
            if GetFileAttributesW(w(&pagefile).as_ptr()) != INVALID_FILE_ATTRIBUTES {
                tags.push("Файл подкачки".into());
            }
            if GetFileAttributesW(w(&hiberfil).as_ptr()) != INVALID_FILE_ATTRIBUTES {
                tags.push("Аварийный дамп памяти".into());
            }
            let mut v = VolumeEntry {
                letters: vec![format!("{}:", letter.to_ascii_uppercase())],
                label,
                fs,
                tags,
                extents: Vec::new(),
            };
            let cnt = (ext.number as usize).min(ext.extents.len());
            for e in ext.extents[..cnt].iter() {
                if e.extent_length > 0 {
                    v.extents.push((e.disk_number, e.starting_offset.max(0) as u64, e.extent_length as u64));
                }
            }
            if !v.extents.is_empty() {
                out.push(v);
            }
        }
    }
    out
}

/// Наложить сведения томов на строки разделов (буквы, метки, ФС, признаки).
#[cfg(windows)]
fn apply_volumes_to_parts(parts: &mut [PartitionRow], disk_number: u32, vols: &[VolumeEntry]) {
    for v in vols {
        for (v_disk, voff, vlen) in &v.extents {
            if *v_disk != disk_number {
                continue;
            }
            for row in parts.iter_mut() {
                if *voff >= row.offset && *voff < row.offset + row.length.max(1) {
                    for l in &v.letters {
                        if !row.letters.contains(l) {
                            row.letters.push(l.clone());
                        }
                    }
                    if row.label.is_none() {
                        row.label = v.label.clone();
                    }
                    if row.fs.is_none() {
                        row.fs = v.fs.clone();
                    }
                    for t in &v.tags {
                        if !row.tags.contains(t) {
                            row.tags.push(t.clone());
                        }
                    }
                }
            }
        }
    }
    // Флаг «Активен» из таблицы разделов.
    for row in parts.iter_mut() {
        if row.boot_active && !row.tags.iter().any(|t| t == "Активен") {
            row.tags.push("Активен".into());
        }
    }
}

/// Кеш разметки всех дисков, полученной одной командой PowerShell
/// (Get-Disk / Get-Partition). Пересчитывается после invalidate_layout_cache().
#[cfg(windows)]
static PS_LAYOUT_CACHE: std::sync::Mutex<Option<std::collections::HashMap<u32, DiskLayout>>> =
    std::sync::Mutex::new(None);

/// Сбросить кеш разметки (например, перед обновлением списка дисков в GUI).
#[cfg(windows)]
pub fn invalidate_layout_cache() {
    if let Ok(mut g) = PS_LAYOUT_CACHE.lock() {
        *g = None;
    }
}

/// Разметка всех дисков через Storage-CIM API (PowerShell Get-Disk/Get-Partition):
/// стиль таблицы, номера разделов, типы (в т.ч. служебные MSR/EFI/Recovery),
/// флаги Система/Загрузка/Активен. Работает и без прав администратора.
#[cfg(windows)]
fn layouts_via_storage_api() -> std::collections::HashMap<u32, DiskLayout> {
    use std::os::windows::process::CommandExt;

    if let Ok(g) = PS_LAYOUT_CACHE.lock() {
        if let Some(map) = g.as_ref() {
            return map.clone();
        }
    }

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const PS_SCRIPT: &str = concat!(
        "$ErrorActionPreference='SilentlyContinue'; ",
        "$d=@(Get-Disk | Select-Object Number,PartitionStyle); ",
        "$p=@(Get-Partition | Select-Object DiskNumber,PartitionNumber,Offset,Size,DriveLetter,Type,GptType,MbrType,IsBoot,IsSystem,IsActive,IsHidden); ",
        "@{disks=$d; parts=$p} | ConvertTo-Json -Compress -Depth 2"
    );

    let mut map: std::collections::HashMap<u32, DiskLayout> = std::collections::HashMap::new();
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", PS_SCRIPT])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    if let Ok(out) = out {
        if out.status.success() {
            if let Ok(txt) = String::from_utf8(out.stdout) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt.trim()) {
                    // Стили таблиц разделов по номеру диска.
                    if let Some(disks) = v.get("disks").and_then(|x| x.as_array()) {
                        for dd in disks {
                            let num = dd.get("Number").and_then(|x| x.as_u64()).unwrap_or(u64::MAX) as u32;
                            let style = dd
                                .get("PartitionStyle")
                                .and_then(|x| x.as_str())
                                .map(|s| match s {
                                    "GPT" => "GPT",
                                    "MBR" => "MBR",
                                    _ => "",
                                })
                                .filter(|s| !s.is_empty());
                            map.insert(num, DiskLayout { style, parts: Vec::new() });
                        }
                    }
                    // Разделы.
                    if let Some(parts) = v.get("parts").and_then(|x| x.as_array()) {
                        for pp in parts {
                            let dn = pp.get("DiskNumber").and_then(|x| x.as_u64()).unwrap_or(u64::MAX) as u32;
                            let Some(lay) = map.get_mut(&dn) else { continue };
                            let Some(off) = pp.get("Offset").and_then(|x| x.as_u64()) else { continue };
                            let Some(len) = pp.get("Size").and_then(|x| x.as_u64()) else { continue };
                            if len == 0 {
                                continue;
                            }
                            let pnum = pp.get("PartitionNumber").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                            let gpt_type = pp
                                .get("GptType")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .trim_matches(|c| c == '{' || c == '}')
                                .to_ascii_lowercase();
                            let type_str = pp.get("Type").and_then(|x| x.as_str()).unwrap_or("");
                            let mbr_type = pp.get("MbrType").and_then(|x| x.as_u64());
                            let is_boot = pp.get("IsBoot").and_then(|x| x.as_bool()).unwrap_or(false);
                            let is_system = pp.get("IsSystem").and_then(|x| x.as_bool()).unwrap_or(false);
                            let is_active = pp.get("IsActive").and_then(|x| x.as_bool()).unwrap_or(false);
                            let is_hidden = pp.get("IsHidden").and_then(|x| x.as_bool()).unwrap_or(false);

                            let (type_ru, type_en, service) = if !gpt_type.is_empty() {
                                gpt_type_name(&gpt_type)
                            } else if let Some((n, e, s)) = match type_str {
                                "IFS" => Some(("Основной раздел", "Basic data", false)),
                                "Basic" => Some(("Основной раздел", "Basic data", false)),
                                "FAT32 XINT13" => Some(("Основной раздел", "Basic data", false)),
                                "System" => Some(("Система (EFI)", "EFI System", false)),
                                "Reserved" => Some(("Служебный (MSR)", "Microsoft reserved", true)),
                                "Recovery" => Some(("Раздел восстановления", "Recovery partition", true)),
                                "OEM" => Some(("Служебный (OEM)", "Service (OEM)", true)),
                                "Unknown" => Some(("Раздел данных", "Data partition", false)),
                                _ => None,
                            } {
                                (n, e, s)
                            } else if let Some(mt) = mbr_type {
                                mbr_type_name(mt as u8)
                            } else {
                                ("Раздел данных", "Data partition", false)
                            };

                            let mut row = PartitionRow {
                                offset: off,
                                length: len,
                                number: Some(pnum),
                                type_ru: type_ru.to_string(),
                                type_en: type_en.to_string(),
                                letters: Vec::new(),
                                label: None,
                                fs: None,
                                tags: Vec::new(),
                                boot_active: is_active,
                                service: service || is_hidden,
                            };
                            if let Some(l) = pp.get("DriveLetter").and_then(|x| x.as_str()) {
                                if !l.is_empty() {
                                    row.letters.push(format!("{}:", l.to_ascii_uppercase()));
                                }
                            }
                            if is_system && !row.tags.iter().any(|t| t == "Система") {
                                row.tags.push("Система".into());
                            }
                            if is_boot && !row.tags.iter().any(|t| t == "Загрузка") {
                                row.tags.push("Загрузка".into());
                            }
                            if is_active && !row.tags.iter().any(|t| t == "Активен") {
                                row.tags.push("Активен".into());
                            }
                            lay.parts.push(row);
                        }
                    }
                }
            }
        }
    }

    // Метки, ФС и файлы подкачки/дампа — по экстентам томов.
    let vols = collect_volume_entries();
    for (dn, lay) in map.iter_mut() {
        apply_volumes_to_parts(&mut lay.parts, *dn, &vols);
        lay.parts.sort_by_key(|p| p.offset);
    }

    if let Ok(mut g) = PS_LAYOUT_CACHE.lock() {
        *g = Some(map.clone());
    }
    map
}

/// Проба разметки диска через IOCTL_DISK_GET_DRIVE_LAYOUT_EX + сопоставление томов.
/// Полная таблица (со служебными разделами MSR/EFI/Recovery) требует права чтения
/// на дескриптор диска — есть только у администратора. Без прав разметка
/// восстанавливается по экстентам логических дисков (без служебных разделов).
#[cfg(windows)]
pub fn probe_disk_layout_win(disk_number: u32, disk_size: u64) -> Option<DiskLayout> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Foundation::GENERIC_READ;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    // CTL_CODE(FILE_DEVICE_DISK, 0x14, METHOD_BUFFERED, FILE_READ_ACCESS)
    const IOCTL_DISK_GET_DRIVE_LAYOUT_EX: u32 = 0x0007_4050;

    let path = format!(r"\\.\PhysicalDrive{disk_number}");
    let path_w = w(&path);
    let vols = collect_volume_entries();

    let mut lay: Option<DiskLayout> = None;
    unsafe {
        // Попытка 1: полная таблица разделов (доступна администратору).
        let h = CreateFileW(
            path_w.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h as isize != -1 {
            // DRIVE_LAYOUT_INFORMATION_EX: заголовок 48 байт + PARTITION_INFORMATION_EX[128] по 64 байта.
            let mut buf = vec![0u8; 48 + 128 * 64];
            let mut ret = 0u32;
            let ok = DeviceIoControl(
                h,
                IOCTL_DISK_GET_DRIVE_LAYOUT_EX,
                std::ptr::null(),
                0,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                &mut ret,
                std::ptr::null_mut(),
            );
            CloseHandle(h);
            if ok != 0 {
                let style_code = i32::from_le_bytes(buf[0..4].try_into().unwrap());
                let count = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
                let mut l = DiskLayout {
                    style: match style_code {
                        0 => Some("MBR"),
                        1 => Some("GPT"),
                        _ => None,
                    },
                    parts: Vec::new(),
                };
                for k in 0..count.min(128) {
                    let b = 48 + k * 64;
                    if b + 64 > buf.len() {
                        break;
                    }
                    let pstyle = i32::from_le_bytes(buf[b..b + 4].try_into().unwrap());
                    let start = i64::from_le_bytes(buf[b + 8..b + 16].try_into().unwrap());
                    let plen = i64::from_le_bytes(buf[b + 16..b + 24].try_into().unwrap());
                    let pnum = u32::from_le_bytes(buf[b + 24..b + 28].try_into().unwrap());
                    if plen <= 0 || start < 0 {
                        continue;
                    }
                    let mut row = PartitionRow {
                        offset: start as u64,
                        length: plen as u64,
                        number: Some(pnum),
                        ..Default::default()
                    };
                    match pstyle {
                        0 => {
                            // MBR-запись: PARTITION_INFORMATION_MBR лежит в объединении со смещения 32
                            // (PartitionType +32, BootIndicator +33).
                            let t = buf[b + 32];
                            let boot = buf[b + 33] != 0;
                            if t == 0x05 || t == 0x0F {
                                continue; // контейнер доп. разделов — логические диски идут отдельными записями
                            }
                            let (name, name_en, svc) = mbr_type_name(t);
                            row.type_ru = name.to_string();
                            row.type_en = name_en.to_string();
                            row.service = svc;
                            row.boot_active = boot;
                        }
                        1 => {
                            // GPT-запись: PARTITION_INFORMATION_GPT = DiskId(16) + PartitionType(16) +
                            // PartitionId(16) + Attributes(8) + Name[36]; объединение со смещения 32,
                            // значит PartitionType — байты 48..64.
                            let guid = fmt_guid(&buf[b + 48..b + 64]);
                            let (name, name_en, svc) = gpt_type_name(&guid);
                            row.type_ru = name.to_string();
                            row.type_en = name_en.to_string();
                            row.service = svc;
                            if guid == "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" {
                                row.tags.push("Система".into());
                            }
                        }
                        _ => {
                            row.type_ru = "Служебный раздел".into();
                            row.type_en = "Service partition".into();
                            row.service = true;
                        }
                    }
                    l.parts.push(row);
                }
                l.parts.sort_by_key(|p| p.offset);
                apply_volumes_to_parts(&mut l.parts, disk_number, &vols);
                lay = Some(l);
            }
        }
    }

    if lay.is_none() {
        // Попытка 2: Storage-CIM API (Get-Disk/Get-Partition) — одна команда на все диски.
        let map = layouts_via_storage_api();
        if let Some(l) = map.get(&disk_number) {
            if !l.parts.is_empty() {
                lay = Some(l.clone());
            }
        }
    }

    if lay.is_none() {
        // Попытка 3 (без прав администратора): восстановить разметку по экстентам томов.
        let mut l = DiskLayout::default();
        for v in &vols {
            for (v_disk, off, len) in &v.extents {
                if *v_disk != disk_number {
                    continue;
                }
                l.parts.push(PartitionRow {
                    offset: *off,
                    length: *len,
                    number: None,
                    type_ru: "Основной раздел".into(),
                    type_en: "Basic data".into(),
                    letters: v.letters.clone(),
                    label: v.label.clone(),
                    fs: v.fs.clone(),
                    tags: v.tags.clone(),
                    boot_active: false,
                    service: false,
                });
            }
        }
        if !l.parts.is_empty() {
            l.parts.sort_by_key(|p| p.offset);
            lay = Some(l);
        }
    }

    let _ = disk_size;
    lay
}

/// Проба разметки диска на Linux через /sys/block + /proc/mounts.
#[cfg(unix)]
pub fn probe_disk_layout_unix(disk_path: &std::path::Path) -> Option<DiskLayout> {
    let base = disk_path.file_name()?.to_string_lossy().to_string();
    let mut lay = DiskLayout::default();
    let rd = std::fs::read_dir(format!("/sys/block/{base}")).ok()?;
    let mut names: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(&base) && n != &base)
        .collect();
    names.sort();
    // Точки монтирования: /proc/mounts.
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    for dev_name in &names {
        let start: u64 = std::fs::read_to_string(format!("/sys/block/{base}/{dev_name}/start"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        let sz: u64 = std::fs::read_to_string(format!("/sys/block/{base}/{dev_name}/size"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        if sz == 0 {
            continue;
        }
        let mut row = PartitionRow {
            offset: start * 512,
            length: sz * 512,
            number: dev_name[base.len()..].parse().ok(),
            type_ru: "Раздел".into(),
            type_en: "Partition".into(),
            ..Default::default()
        };
        for line in mounts.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() >= 3 && f[0].ends_with(dev_name.as_str()) {
                row.fs = Some(f[2].to_uppercase());
                row.letters.push(f[1].to_string());
                if f[1] == "/" {
                    row.tags.push("Загрузка".into());
                }
            }
        }
        // Метки томов: /dev/disk/by-label/<метка> -> /dev/sdaN.
        if let Ok(lbls) = std::fs::read_dir("/dev/disk/by-label") {
            for e in lbls.flatten() {
                let tgt = std::fs::read_link(e.path()).unwrap_or_default();
                if tgt.to_string_lossy().ends_with(dev_name.as_str()) {
                    row.label = Some(e.file_name().to_string_lossy().to_string());
                }
            }
        }
        lay.parts.push(row);
    }
    if lay.parts.is_empty() {
        return None;
    }
    Some(lay)
}

/// Разметка диска для тестового стенда BADSECTOR_TEST_MULTI (имитация реального ПК).
#[cfg(any(windows, unix))]
pub fn mock_disk_layout(disk_number: u32, disk_size: u64) -> Option<DiskLayout> {
    let mib = 1024 * 1024u64;
    let part = |off: u64, len: u64, tr: &str, te: &str, svc: bool, letter: &str, label: &str, fs: &str, tags: &[&str]| PartitionRow {
        offset: off,
        length: len,
        number: None,
        type_ru: tr.into(),
        type_en: te.into(),
        letters: if letter.is_empty() { vec![] } else { vec![letter.into()] },
        label: if label.is_empty() { None } else { Some(label.into()) },
        fs: if fs.is_empty() { None } else { Some(fs.into()) },
        tags: tags.iter().map(|s| s.to_string()).collect(),
        boot_active: false,
        service: svc,
    };
    let mut lay = DiskLayout { style: Some("GPT"), parts: vec![] };
    match disk_number {
        0 => {
            lay.parts.push(part(mib, 100 * mib, "Система (EFI)", "EFI System", false, "", "", "", &["Система"]));
            let c_len = 476_000_000_000u64;
            lay.parts.push(part(
                101 * mib,
                c_len,
                "Основной раздел", "Basic data",
                false,
                "C:",
                "WIN10_nVMe",
                "NTFS",
                &["Загрузка", "Файл подкачки", "Аварийный дамп памяти"],
            ));
            lay.parts.push(part(
                101 * mib + c_len,
                750 * mib,
                "Раздел восстановления", "Recovery partition",
                true,
                "",
                "",
                "",
                &[],
            ));
            // хвост — неразмеченное место
        }
        1 => {
            lay.parts.push(part(
                mib,
                disk_size - mib,
                "Основной раздел", "Basic data",
                false,
                "D:",
                "FOTO",
                "NTFS",
                &[],
            ));
        }
        5 => {
            // Как у реального диска пользователя (R28): MBR «Сейф (E:)» почти
            // на весь диск + хвостом «Раздел восстановления» (~516 МБ).
            lay.style = Some("MBR");
            let e_len = disk_size - mib - 541_000_000u64;
            lay.parts.push(part(
                mib,
                e_len,
                "Основной раздел", "Basic data",
                false,
                "F:",
                "ФОТОАРХИВ",
                "NTFS",
                &[],
            ));
            lay.parts.push(part(
                mib + e_len,
                541_000_000,
                "Раздел восстановления", "Recovery partition",
                true,
                "",
                "",
                "",
                &[],
            ));
        }
        6 => {
            lay.style = Some("MBR");
            lay.parts.push(part(mib, disk_size - mib, "Основной раздел", "Basic data", false, "", "", "", &[]));
        }
        _ => {
            lay.parts.push(part(
                mib,
                disk_size - 2 * mib,
                "Основной раздел", "Basic data",
                false,
                match disk_number {
                    2 => "K:",
                    3 => "M:",
                    _ => "E:",
                },
                match disk_number {
                    3 => "WIN11_GAME_",
                    _ => "",
                },
                "FAT32",
                &[],
            ));
        }
    }
    lay.parts.sort_by_key(|p| p.offset);
    Some(lay)
}

/// Виртуальный диск (VHD/VHDX-файл, песочница, RAM-диск)? Сканить в нём
/// нечего — «битые сектора» бывают только у физического носителя под файлом.
/// Признаки: шина 14 (Virtual) / 15 (FileBacked) или «virtual» в модели
/// («Msft Virtual Disk», «Virtual HD»…). Показывать их в списке нельзя:
/// они появляются-исчезают на лету и только путают (R45).
#[cfg_attr(not(windows), allow(dead_code))] // вызовы за cfg(windows)
fn is_virtual_disk(model: &str, bus_type: u32) -> bool {
    const BUS_VIRTUAL: u32 = 14;
    const BUS_FILEBACKED: u32 = 15;
    bus_type == BUS_VIRTUAL
        || bus_type == BUS_FILEBACKED
        || model.to_lowercase().contains("virtual")
}

/// Картридер ли по строке дескриптора? Там карты памяти, а не ATA-диск —
/// SAT-опрос не имеет смысла (R37).
#[cfg_attr(not(windows), allow(dead_code))] // вызовы за cfg(windows)
fn is_card_reader_model(model: &str) -> bool {
    let m = model.trim().to_lowercase();
    m.contains("card reader")
        || m.contains("картридер")
        || m.contains("multi card")
        || m.contains("multi-card")
}

/// Похоже ли USB-устройство на мост/коробку с диском, а не на флешку/картридер?
/// Мосты часто поднимают флаг «съёмный», поэтому несъёмный USB — точно мост,
/// а съёмный — мост только если имя характерное: «WD G HM321External»,
/// «USB to ATA/ATAPI bridge», «JMS5xx», «ASMT21xx», «Initio», «Sunplus»…
/// (С R37 в опросе не участвует: док-станции отдают в дескрипторе модель
/// самого диска — «Hitachi HTS541616J9SA00» — и фильтр их пропускал.
/// Оставлено для истории/отладки.)
#[allow(dead_code)]
fn is_usb_bridge(model: &str, removable: bool) -> bool {
    if !removable {
        return true;
    }
    let m = model.trim().to_lowercase();
    if m.is_empty() {
        return false;
    }
    ["external", "sata", "ide", "bridge", "jms5", "asm1", "asm2", "asmt", "initio", "sunplus", "usb to", "esata"]
        .iter()
        .any(|h| m.contains(h))
}

/// Кэш SAT-идентификации: путь + личность дескриптора → (модель, серийник) диска.
/// Ключ включает дескрипторные модель/серийник: у SAT-моста серийник дескриптора —
/// серийник самого диска (диск заменили → ключ другой → перезапрос), у «глупого»
/// моста постоянные поля кэшируют отрицательный результат (не мучаем мост заново).
#[cfg(windows)]
static IDENT_CACHE: std::sync::Mutex<
    Option<std::collections::HashMap<String, (String, String, Option<bool>)>>,
> = std::sync::Mutex::new(None);

/// Настоящая модель/серийник диска за USB-мостом + линия ATA (smartctl SAT, кэш).
#[cfg(windows)]
fn identity_for(path: &str, size: u64, desc_model: &str, desc_serial: &str) -> (String, String, Option<bool>) {
    let key = format!(
        "{path}|{size}|{}|{}",
        desc_model.trim(),
        desc_serial.trim()
    );
    let mut g = IDENT_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(Default::default);
    if let Some(v) = map.get(&key) {
        return v.clone();
    }
    let v = crate::smart::probe_identity(std::path::Path::new(path)).unwrap_or_default();
    eprintln!(
        "[wininfo] SAT-идентификация {}: модель «{}», серийник «{}», линия {}",
        path,
        v.0,
        v.1,
        match v.2 {
            Some(true) => "SATA",
            Some(false) => "PATA/IDE",
            None => "неизвестна",
        }
    );
    map.insert(key, v.clone());
    v
}

/// Выбрать серийник для привязки чекпоинтов: дескриптор моста может быть пустым
/// или «подушечным» (мост подставляет свой номер с набивкой, напр.
/// «334336565954_____________») — тогда берём серийник самого диска из SAT-IDENTIFY.
#[cfg_attr(not(windows), allow(dead_code))] // вызовы за cfg(windows)
fn better_serial(desc_serial: &str, ident_serial: &str) -> String {
    let t = desc_serial.trim();
    if !t.is_empty() && t.chars().count() <= 20 {
        return t.to_string();
    }
    ident_serial.trim().to_string()
}

/// Перечислить диски.
/// `probe_identity` — опрашивать ли USB-мосты через SAT ради настоящей модели
/// диска (smartctl, до ~4 с на мост, результат кэшируется). Стартовый вызов GUI
/// делает false (окно не должно ждать), фоновое «Обновить список» — true.
pub fn enumerate(probe_identity: bool) -> Vec<DriveInfo> {
    #[cfg(not(windows))]
    {
        // На Linux ветки опроса мостов за cfg(windows) — гасим «неиспользуемый».
        let _ = probe_identity;
    }
    let mut out = Vec::new();

    // Тестовый файл-образ (для разработки и для скана образа без прав).
    if let Ok(p) = std::env::var("BADSECTOR_TEST_FILE") {
        if let Ok(md) = std::fs::metadata(&p) {
            out.push(DriveInfo {
                number: u32::MAX,
                path: p.clone(),
                size: md.len(),
                model: "ФАЙЛ-ОБРАЗ (тест)".into(),
                removable: false,
                system: false,
                access: true,
                is_file: true,
                letters: String::new(),
                serial: String::new(),
                real_model: String::new(),
                sat_sata: None,
                bus_type: 0,
                layout: None,
            });
        }
    }

    // Тестовый стенд из 7 дисков для проверки вёрстки списка под Xvfb (только при явной переменной).
    if std::env::var("BADSECTOR_TEST_MULTI").ok().as_deref() == Some("1") {
        let mock = [
            // (номер, модель, объём, съёмный, системный, буквы, шина STORAGE_BUS_TYPE)
            (0, "NX-512", 512_110_190_592u64, false, true, "C:", 17u32), // NVMe
            (1, "WDC WD5000LPCX-24VHAT0", 500_107_862_016, false, false, "D:", 11), // SATA
            (2, "Kingston DataTraveler 2.0", 7_757_398_016, true, false, "K:", 7), // USB flash
            (3, "USB3.0 FLASH DRIVE", 31_037_849_600, true, false, "M:", 7), // USB flash
            (4, "Multiple Card Reader", 7_742_685_184, true, false, "E:", 7), // картридер
            (5, "WD A MQ01AExternal", 320_072_933_376, true, false, "F:", 7), // USB-SATA мост (флаг «съёмный», как у WD-мостов)
        ];
        for (num, model, sz, rem, sys, let_, bus) in mock {
            // У «моста» диска 5 подставляем настоящую модель диска (R26): проверка
            // показа «настоящая модель + мост в скобках» под Xvfb.
            let real = if num == 5 { "SAMSUNG HM321HI" } else { "" };
            // Диск 5: SAMSUNG HM321HI — 2.5" PATA (IDE) за USB-мостом (R36).
            let sat_link = if num == 5 { Some(false) } else { None };
            out.push(DriveInfo {
                number: num,
                path: format!("/tmp/mock_disk_{num}"),
                size: sz,
                model: model.into(),
                real_model: real.into(),
                sat_sata: sat_link,
                removable: rem,
                system: sys,
                access: true,
                is_file: false,
                letters: let_.into(),
                serial: String::new(),
                bus_type: bus,
                layout: mock_disk_layout(num, sz),
            });
        }
        return out;
    }

    #[cfg(windows)]
    {
        let sys = system_disk_number();
        let lmap = drive_letters_map();
        for i in 0..32u32 {
            let path = format!(r"\\.\PhysicalDrive{}", i);
            // Проба без прав: различаем «нет файла» (2) и «нет доступа» (5).
            use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_FILE_NOT_FOUND};
            use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
            let path_w = w(&path);
            unsafe {
                let h = CreateFileW(
                    path_w.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                );
                let exists;
                let mut access = false;
                let mut size = 0u64;
                if h as isize != -1 {
                    exists = true;
                    access = true;
                    // Размер диска есть и без прав: IOCTL_DISK_GET_DRIVE_GEOMETRY_EX.
                    size = disk_size_from_handle(h);
                    CloseHandle(h);
                } else {
                    let e = GetLastError();
                    // 5 = ERROR_ACCESS_DENIED (диск есть, прав нет); 2 = файла нет
                    let _ = ERROR_FILE_NOT_FOUND;
                    exists = e == 5;
                }
                if !exists {
                    continue;
                }
                // «Диск-призрак»: Windows оставляет мёртвую запись старого подключения
                // (выткнули SATA — воткнули через USB-переходник, hot-unplug).
                // Узел \\.\PhysicalDriveN открывается, но геометрия отвечает 0.
                // В «Управлении дисками» он же выглядит как «Неизвестно / Не проинициализирован».
                // Реальный диск при этом живёт под новым номером — призрак из списка убираем.
                if access && size == 0 {
                    eprintln!("[wininfo] PhysicalDrive{i}: пропуск диска-призрака (узел открыт, размер 0)");
                    continue;
                }
                let (model, removable, serial, bus_type) = storage_descriptor(&path);
                // R45: виртуальные диски (VHD/VHDX и пр.) не показываем.
                if is_virtual_disk(&model, bus_type) {
                    continue;
                }
                // Настоящая модель/серийник диска за USB-мостом (R26): мост в
                // дескрипторе часто подставляет своё имя. Мосты нередко поднимают
                // флаг «съёмный» — опознаём их и по имени (R26b).
                let mut real_model = String::new();
                let mut serial = serial;
                let mut sat_sata = None;
                // R37: SAT-опрос ЛЮБОГО USB-диска, кроме картридеров. Док-станции
                // и некоторые мосты отдают в дескрипторе модель самого диска
                // («Hitachi HTS541616J9SA00 USB Device»), фильтр по имени их
                // пропускал — классификация падала в «USB-флешка». Флешки
                // отвечают быстро ошибкой, кэш не даёт опрашивать повторно.
                if probe_identity
                    && bus_type == 7
                    && access
                    && size > 0
                    && !is_card_reader_model(&model)
                {
                    let ident = identity_for(&path, size, &model, &serial);
                    real_model = ident.0;
                    serial = better_serial(&serial, &ident.1);
                    sat_sata = ident.2;
                }
                let layout = probe_disk_layout_win(i, size);
                out.push(DriveInfo {
                    number: i,
                    path,
                    size,
                    model: if model.is_empty() {
                        "модель неизвестна".to_string()
                    } else {
                        model
                    },
                    real_model,
                    sat_sata,
                    removable,
                    system: sys == Some(i),
                    access,
                    is_file: false,
                    letters: lmap.get(&i).cloned().unwrap_or_default(),
                    serial,
                    bus_type,
                    layout,
                });
            }
        }
    }

    #[cfg(unix)]
    {
        let sys_root = unix_root_disk();
        if let Ok(rd) = std::fs::read_dir("/sys/block") {
            let mut names: Vec<String> = rd
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| {
                    n.starts_with("sd") || n.starts_with("nvme") || n.starts_with("hd") || n.starts_with("mmcblk")
                })
                .collect();
            names.sort();
            for n in names {
                let size_sectors: u64 = std::fs::read_to_string(format!("/sys/block/{}/size", n))
                    .ok()
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(0);
                let model = std::fs::read_to_string(format!("/sys/block/{}/device/model", n))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let removable = std::fs::read_to_string(format!("/sys/block/{}/removable", n))
                    .map(|s| s.trim() == "1")
                    .unwrap_or(false);
                let path = format!("/dev/{}", n);
                let access = std::fs::OpenOptions::new().read(true).open(&path).is_ok();
                let layout = probe_disk_layout_unix(std::path::Path::new(&path));
                out.push(DriveInfo {
                    number: 0,
                    path,
                    size: size_sectors * 512,
                    model: if model.is_empty() { n.clone() } else { model },
                    real_model: String::new(),
                    sat_sata: None,
                    removable,
                    system: sys_root.as_deref() == Some(n.as_str()),
                    access,
                    is_file: false,
                    letters: String::new(),
                    serial: String::new(),
                    bus_type: 0,
                    layout,
                });
            }
        }
    }

    out
}

/// Размер сектора диска в байтах (по умолчанию 512).
#[cfg(windows)]
pub fn probe_sector_size(path: &str) -> u64 {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{DISK_GEOMETRY_EX, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX};
    let path_w = w(path);
    unsafe {
        let h = CreateFileW(
            path_w.as_ptr(),
            windows_sys::Win32::Foundation::GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h as isize == -1 {
            return 512;
        }
        let mut geo: DISK_GEOMETRY_EX = std::mem::zeroed();
        let mut ret = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
            std::ptr::null(),
            0,
            &mut geo as *mut _ as *mut _,
            std::mem::size_of::<DISK_GEOMETRY_EX>() as u32,
            &mut ret,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        if ok == 0 {
            return 512;
        }
        // DISK_GEOMETRY { i64 Cylinders; i32 MediaType; u32 TracksPerCylinder;
        //                 u32 SectorsPerTrack; u32 BytesPerSector; } = 24 байта
        let bps = geo.Geometry.BytesPerSector as u64;
        if bps == 0 || bps > 4096 {
            512
        } else {
            bps
        }
    }
}

#[cfg(unix)]
pub fn probe_sector_size(path: &str) -> u64 {
    // /dev/sda -> sda, /dev/nvme0n1 -> nvme0n1
    if let Some(name) = path.strip_prefix("/dev/") {
        if let Ok(s) = std::fs::read_to_string(format!("/sys/block/{}/queue/hw_sector_size", name)) {
            if let Ok(v) = s.trim().parse::<u64>() {
                if v > 0 && v <= 4096 {
                    return v;
                }
            }
        }
    }
    512
}

#[cfg(not(any(windows, unix)))]
pub fn probe_sector_size(_path: &str) -> u64 {
    512
}

/// Диск, с которого смонтирован корень (Linux).
#[cfg(unix)]
fn unix_root_disk() -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/mounts").ok()?;
    let root_dev = mounts
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some("/"))?
        .split_whitespace()
        .next()?
        .to_string();
    let name = root_dev.trim_start_matches("/dev/");
    // /dev/sda1 -> sda, /dev/nvme0n1p2 -> nvme0n1, /dev/mmcblk0p1 -> mmcblk0
    let base = if let Some(stripped) = name.strip_prefix("nvme") {
        let cut = stripped.rfind('p')?;
        format!("nvme{}", &stripped[..cut])
    } else if name.starts_with("mmcblk") {
        let cut = name.rfind('p')?;
        name[..cut].to_string()
    } else {
        let cut = name
            .char_indices()
            .find(|(_, c)| c.is_ascii_digit())
            .map(|(i, _)| i)
            .unwrap_or(name.len());
        name[..cut].to_string()
    };
    Some(base)
}

/// Прямая диагностика носителя для USB-флешек, картридеров и образов,
/// которые не отдают аппаратную таблицу атрибутов S.M.A.R.T.
#[derive(Debug, Clone, Default)]
pub struct MediaDiag {
    pub model: Option<String>,
    pub revision: Option<String>,
    pub serial: Option<String>,
    pub bus_type: u32,
    pub removable: bool,
    pub writable: Option<bool>,
    pub size_bytes: u64,
    pub sector_size: u64,
    pub part_scheme: Option<String>,
    pub letters: String,
    pub vol_label: Option<String>,
    pub vol_fs: Option<String>,
    pub vol_total_bytes: Option<u64>,
    pub vol_free_bytes: Option<u64>,
    pub read_start_ms: Option<f64>,
    pub read_mid_ms: Option<f64>,
    pub read_end_ms: Option<f64>,
    pub read_error: Option<String>,
}

/// Очистка серийного номера USB-мостов от мусорных байтов (например, хвоста 0xFF -> 'я').
#[cfg(windows)]
fn clean_usb_serial(s: &str) -> Option<String> {
    let trimmed: String = s
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_graphic() && *c != '\u{7f}')
        .collect();
    let trimmed = trimmed.trim_end_matches('_').trim().to_string();
    if trimmed.len() >= 3 {
        Some(trimmed)
    } else {
        None
    }
}

/// Определение схемы разделов по сектору 0 (MBR / GPT / Superfloppy).
fn detect_scheme_from_sector0(buf: &[u8]) -> Option<String> {
    if buf.len() < 512 {
        return None;
    }
    if &buf[3..11] == b"NTFS    " {
        return Some("Без таблицы (NTFS)".into());
    }
    if &buf[3..11] == b"EXFAT   " {
        return Some("Без таблицы (exFAT)".into());
    }
    if &buf[82..87] == b"FAT32" || &buf[54..57] == b"FAT" {
        return Some("Без таблицы (FAT)".into());
    }
    let sig = buf[510] == 0x55 && buf[511] == 0xAA;
    if sig {
        for p in 0..4 {
            let off = 446 + p * 16;
            if buf[off + 4] == 0xEE {
                return Some("GPT".into());
            }
        }
        return Some("MBR".into());
    }
    if buf[..512].iter().all(|&b| b == 0) {
        Some("Чистый (не размечен)".into())
    } else {
        Some("RAW / нестандартная".into())
    }
}

/// Быстрый безопасный опрос USB/Flash-носителя (дескриптор, защита от записи, том и 3 точки чтения).
pub fn probe_media_diag(disk_path: & std::path::Path) -> MediaDiag {
    use crate::disk::{DiskIO, FileDisk};
    use std::time::Instant;

    let raw = disk_path.to_string_lossy().to_string();
    let mut diag = MediaDiag {
        sector_size: probe_sector_size(&raw),
        ..Default::default()
    };

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, GetDiskFreeSpaceExW, GetVolumeInformationW, FILE_SHARE_READ,
            FILE_SHARE_WRITE, OPEN_EXISTING,
        };
        use windows_sys::Win32::System::IO::DeviceIoControl;
        use windows_sys::Win32::System::Ioctl::{
            IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, StorageDeviceProperty,
            STORAGE_PROPERTY_QUERY,
        };

        const IOCTL_DISK_IS_WRITABLE: u32 = 0x0007_0024;
        const ERROR_WRITE_PROTECT: u32 = 19;

        let path_w = w(&raw);
        unsafe {
            let h = CreateFileW(
                path_w.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if h as isize != -1 {
                diag.size_bytes = disk_size_from_handle(h as _);

                // 1) STORAGE_DEVICE_DESCRIPTOR (модель, ревизия прошивки, серийник, шина)
                let mut query: STORAGE_PROPERTY_QUERY = std::mem::zeroed();
                query.PropertyId = StorageDeviceProperty as i32;
                query.QueryType = PropertyStandardQuery as i32;
                let mut buf = vec![0u8; 1024];
                let mut ret = 0u32;
                let ok = DeviceIoControl(
                    h,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    &query as *const _ as *const _,
                    std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                    buf.as_mut_ptr() as *mut _,
                    buf.len() as u32,
                    &mut ret,
                    std::ptr::null_mut(),
                );
                let got = (ret as usize).min(buf.len());
                if ok != 0 && got >= 32 {
                    let rem_media = buf[10] != 0;
                    let v_off = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize;
                    let p_off = u32::from_le_bytes([buf[16], buf[17], buf[18], buf[19]]) as usize;
                    let r_off = u32::from_le_bytes([buf[20], buf[21], buf[22], buf[23]]) as usize;
                    let s_off = u32::from_le_bytes([buf[24], buf[25], buf[26], buf[27]]) as usize;
                    let bus = u32::from_le_bytes([buf[28], buf[29], buf[30], buf[31]]);
                    diag.bus_type = bus;
                    diag.removable = rem_media || bus == 7 || bus == 12 || bus == 13;

                    let vend = if v_off > 0 && v_off < got {
                        read_cstr(&buf[v_off..got]).trim().to_string()
                    } else {
                        String::new()
                    };
                    let prod = if p_off > 0 && p_off < got {
                        read_cstr(&buf[p_off..got]).trim().to_string()
                    } else {
                        String::new()
                    };
                    let joined = format!("{vend} {prod}")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !joined.is_empty() {
                        diag.model = Some(joined);
                    }
                    if r_off > 0 && r_off < got {
                        let rev = read_cstr(&buf[r_off..got]).trim().to_string();
                        if !rev.is_empty() {
                            diag.revision = Some(rev);
                        }
                    }
                    if s_off > 0 && s_off < got {
                        let ser = read_cstr(&buf[s_off..got]);
                        diag.serial = clean_usb_serial(&ser);
                    }
                }

                // 2) Проверка защиты от записи (IOCTL_DISK_IS_WRITABLE)
                let wr_ok = DeviceIoControl(
                    h,
                    IOCTL_DISK_IS_WRITABLE,
                    std::ptr::null(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    &mut ret,
                    std::ptr::null_mut(),
                );
                if wr_ok != 0 {
                    diag.writable = Some(true);
                } else if GetLastError() == ERROR_WRITE_PROTECT {
                    diag.writable = Some(false);
                }

                CloseHandle(h);
            }
        }

        // 3) Сведения о смонтированном томе (буква, метка, файловая система, свободное место)
        let lower = raw.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix(r"\\.\physicaldrive") {
            if let Ok(dnum) = rest.parse::<u32>() {
                let lmap = drive_letters_map();
                if let Some(lets) = lmap.get(&dnum) {
                    diag.letters = lets.clone();
                    if let Some(first_ch) = lets.chars().find(|c| c.is_ascii_alphabetic()) {
                        let root_str = format!("{}:\\", first_ch.to_ascii_uppercase());
                        let root_w = w(&root_str);
                        unsafe {
                            let mut vname = [0u16; 262];
                            let mut fsname = [0u16; 262];
                            if GetVolumeInformationW(
                                root_w.as_ptr(),
                                vname.as_mut_ptr(),
                                260,
                                std::ptr::null_mut(),
                                std::ptr::null_mut(),
                                std::ptr::null_mut(),
                                fsname.as_mut_ptr(),
                                260,
                            ) != 0
                            {
                                let vn_end = vname.iter().position(|&c| c == 0).unwrap_or(0);
                                let fn_end = fsname.iter().position(|&c| c == 0).unwrap_or(0);
                                let vn = String::from_utf16_lossy(&vname[..vn_end]).trim().to_string();
                                let fs = String::from_utf16_lossy(&fsname[..fn_end]).trim().to_string();
                                if !vn.is_empty() {
                                    diag.vol_label = Some(vn);
                                }
                                if !fs.is_empty() {
                                    diag.vol_fs = Some(fs);
                                }
                            }
                            let mut free_b = 0u64;
                            let mut total_b = 0u64;
                            if GetDiskFreeSpaceExW(
                                root_w.as_ptr(),
                                &mut free_b as *mut _,
                                &mut total_b as *mut _,
                                std::ptr::null_mut(),
                            ) != 0
                            {
                                diag.vol_free_bytes = Some(free_b);
                                diag.vol_total_bytes = Some(total_b);
                            }
                        }
                    }
                }
            }
        }
    }

    // 4) Экспресс-проверка чтения в 3 точках носителя (начало, середина, конец) по 4096 байт
    match FileDisk::open(disk_path, true, diag.sector_size.max(512)) {
        Ok(mut d) => {
            let sz = d.size_bytes();
            if sz > 0 {
                diag.size_bytes = sz;
            }
            let block = 4096usize;
            if sz >= block as u64 {
                let mut buf = vec![0u8; block];

                // Начало (LBA 0)
                let t0 = Instant::now();
                match d.read_at(0, &mut buf) {
                    Ok(_) => {
                        diag.read_start_ms = Some(t0.elapsed().as_secs_f64() * 1000.0);
                        diag.part_scheme = detect_scheme_from_sector0(&buf);
                    }
                    Err(e) => diag.read_error = Some(format!("Сектор 0: {e}")),
                }

                // Середина
                let mid_off = ((sz / 2) / 4096) * 4096;
                let t1 = Instant::now();
                match d.read_at(mid_off, &mut buf) {
                    Ok(_) => diag.read_mid_ms = Some(t1.elapsed().as_secs_f64() * 1000.0),
                    Err(e) if diag.read_error.is_none() => {
                        diag.read_error = Some(format!("Середина диска: {e}"));
                    }
                    _ => {}
                }

                // Конец
                let end_off = (sz.saturating_sub(65536) / 4096) * 4096;
                let t2 = Instant::now();
                match d.read_at(end_off, &mut buf) {
                    Ok(_) => diag.read_end_ms = Some(t2.elapsed().as_secs_f64() * 1000.0),
                    Err(e) if diag.read_error.is_none() => {
                        diag.read_error = Some(format!("Конец диска: {e}"));
                    }
                    _ => {}
                }
            }
        }
        Err(e) => {
            if diag.size_bytes > 0 {
                diag.read_error = Some(e.to_string());
            }
        }
    }

    diag
}


#[cfg(test)]
mod tests {
    /// R26: честный серийник дескриптора оставляем, «подушку» моста заменяем
    /// на серийник диска из SAT-IDENTIFY, пустой дескриптор тоже заменяем.
    #[test]
    fn r26_better_serial() {
        assert_eq!(super::better_serial("S27RJDSZ301706", "IGNORED"), "S27RJDSZ301706");
        assert_eq!(
            super::better_serial("334336565954_____________", " VD93Z8HBEF4KLC "),
            "VD93Z8HBEF4KLC"
        );
        assert_eq!(super::better_serial("", "REALSERIAL1"), "REALSERIAL1");
        assert_eq!(super::better_serial("   ", ""), "");
    }

    /// R26b: мосты часто со флагом «съёмный» — опознаём по имени; флешки и
    /// картридеры не мосты.
    #[test]
    fn r26b_usb_bridge_detection() {
        // R45: виртуальные диски скрыты.
        assert!(super::is_virtual_disk("Msft Virtual Disk", 14));
        assert!(super::is_virtual_disk("Anything", 14));
        assert!(super::is_virtual_disk("Anything", 15));
        assert!(super::is_virtual_disk("Microsoft Virtual Disk", 7));
        assert!(!super::is_virtual_disk("Hitachi HTS541616J9SA00", 7));
        assert!(!super::is_virtual_disk("NX-512", 17));
        assert!(super::is_card_reader_model("Multiple Card Reader"));
        assert!(super::is_card_reader_model("multi-card reader"));
        assert!(!super::is_card_reader_model("Hitachi HTS541616J9SA00"));
        assert!(!super::is_card_reader_model("USB3.0 FLASH DRIVE"));
        assert!(super::is_usb_bridge("WD G HM321External", true));
        assert!(super::is_usb_bridge("USB to ATA/ATAPI bridge", true));
        assert!(super::is_usb_bridge("JMicron JMS567", true));
        assert!(super::is_usb_bridge("ASMT 2105", true));
        assert!(super::is_usb_bridge("WD A MQ01AExternal", false));
        assert!(super::is_usb_bridge("", false));
        assert!(!super::is_usb_bridge("Kingston DataTraveler 2.0", true));
        assert!(!super::is_usb_bridge("Multiple Card Reader", true));
        assert!(!super::is_usb_bridge("USB3.0 FLASH DRIVE", true));
        assert!(!super::is_usb_bridge("", true));
    }
}

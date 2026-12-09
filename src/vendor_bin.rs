//! Встроенные бинарные ресурсы (R39, версия 1.0.0): smartctl и его Cygwin-DLL
//! зашиты в исполняемый файл — дистрибутив «всё в одном», без папок и батников.
//! При первом обращении бандл распаковывается в
//! `%LOCALAPPDATA%\BadSectorPartitioner\` (тот же пользователь при запуске от
//! администратора — кэш общий); DLL лежат рядом с smartctl.exe, как Windows
//! требует для поиска зависимостей.

pub static SMARTCTL: &[u8] = include_bytes!("../vendor/smartctl.exe");
pub static CYGGCC_S_SEH_1: &[u8] = include_bytes!("../vendor/cyggcc_s-seh-1.dll");
pub static CYGICONV_2: &[u8] = include_bytes!("../vendor/cygiconv-2.dll");
pub static CYGINTL_8: &[u8] = include_bytes!("../vendor/cygintl-8.dll");
pub static CYGSTDCPP_6: &[u8] = include_bytes!("../vendor/cygstdc++-6.dll");
pub static CYGWIN1: &[u8] = include_bytes!("../vendor/cygwin1.dll");

/// (имя файла, содержимое) всех файлов бандла.
pub const BUNDLE: &[(&str, &[u8])] = &[
    ("smartctl.exe", SMARTCTL),
    ("cyggcc_s-seh-1.dll", CYGGCC_S_SEH_1),
    ("cygiconv-2.dll", CYGICONV_2),
    ("cygintl-8.dll", CYGINTL_8),
    ("cygstdc++-6.dll", CYGSTDCPP_6),
    ("cygwin1.dll", CYGWIN1),
];

/// Каталог с распакованным бандлом (создаёт/обновляет файлы при первом вызове,
/// результат кэшируется). None — некуда писать (нет LOCALAPPDATA/TEMP или диск
/// недоступен); вызывающий код должен упасть на внешние источники smartctl.
#[cfg(windows)]
pub fn extract_bundle() -> Option<std::path::PathBuf> {
    use std::sync::OnceLock;
    static DIR: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    DIR.get_or_init(extract_bundle_impl).clone()
}

/// На не-Windows бандл не используется (system smartctl из PATH).
#[cfg(not(windows))]
pub fn extract_bundle() -> Option<std::path::PathBuf> {
    None
}

#[cfg(windows)]
fn extract_bundle_impl() -> Option<std::path::PathBuf> {
    let base = std::env::var("LOCALAPPDATA")
        .ok()
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var("TEMP").ok().map(std::path::PathBuf::from))?;
    let dir = base.join("BadSectorPartitioner");
    std::fs::create_dir_all(&dir).ok()?;

    for (name, bytes) in BUNDLE {
        let p = dir.join(name);
        let need_write = std::fs::metadata(&p)
            .map(|m| m.len() != bytes.len() as u64)
            .unwrap_or(true);
        if need_write {
            if std::fs::write(&p, bytes).is_err() {
                // Файл может уже корректно лежать (гонка двух нитей) —
                // тогда просто продолжаем, иначе бандл недоступен.
                if std::fs::metadata(&p).map(|m| m.len() != bytes.len() as u64).unwrap_or(true) {
                    return None;
                }
            }
        }
    }
    Some(dir)
}

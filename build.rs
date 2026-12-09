//! Сборочные скрипты: иконка приложения в exe (R40, версия 1.0.0).
//! На Windows-целях windres встраивает vendor/app.ico как ресурс
//! (виден в Проводнике, на панели задач и в заголовке окна).

fn main() {
    println!("cargo:rerun-if-changed=vendor/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
            Ok("gnu") => {
                // MinGW: используем windres напрямую (доступен в gcc-mingw-w64).
                let out = std::env::var("OUT_DIR").unwrap();
                let icon_path = std::path::Path::new("vendor/app.ico")
                    .canonicalize()
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                // Иконка + ресурс версии: Свойства → Подробно показывают 1.0.0.
                let rc = format!(
                    "1 ICON \"{icon}\"\n\
                     1 VERSIONINFO\n\
                     FILEVERSION 1,1,2,0\n\
                     PRODUCTVERSION 1,1,2,0\n\
                     BEGIN\n\
                       BLOCK \"StringFileInfo\"\n\
                       BEGIN\n\
                         BLOCK \"040904B0\"\n\
                         BEGIN\n\
                           VALUE \"FileDescription\", \"BadSector Partitioner — защита диска от битых секторов\"\n\
                           VALUE \"ProductName\", \"BadSector Partitioner\"\n\
                           VALUE \"FileVersion\", \"1.1.2\"\n\
                           VALUE \"ProductVersion\", \"1.1.2\"\n\
                           VALUE \"OriginalFilename\", \"BadSectorPartitioner-1.1.2.exe\"\n\
                         END\n\
                       END\n\
                       BLOCK \"VarFileInfo\"\n\
                       BEGIN\n\
                         VALUE \"Translation\", 0x409, 0x04B0\n\
                       END\n\
                     END\n",
                    icon = icon_path
                );
                let rc_path = std::path::Path::new(&out).join("icon.rc");
                std::fs::write(&rc_path, rc).unwrap();
                let res = std::path::Path::new(&out).join("icon.res");
                let st = std::process::Command::new("x86_64-w64-mingw32-windres")
                    .args([
                        &rc_path.to_string_lossy(),
                        "-O",
                        "coff",
                        &res.to_string_lossy(),
                    ])
                    .status()
                    .expect("windres не найден — нужен пакет gcc-mingw-w64-x86-64");
                assert!(st.success(), "windres упал при сборке ресурса иконки");
                println!("cargo:rustc-link-arg-binaries={}", res.to_string_lossy());
                println!("cargo:rustc-link-arg={}", res.to_string_lossy());
            }
            _ => {
                // MSVC-сборка здесь не делается; для неё добавить winresource.
            }
        }
    }
}

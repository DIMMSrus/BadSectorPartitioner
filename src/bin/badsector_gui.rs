//! Точка входа GUI (badsector-gui).
//! Запуск: badsector-gui.exe (от администратора — для доступа к дискам).

// Оконная подсистема Windows (R43): никакого консольного окна рядом с
// приложением — запускается сразу окно программы, как у обычных приложений.
// В debug-сборках консоль остаётся (удобно смотреть eprintln!-логи).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(e) = badsector_partitioner::gui::run() {
        eprintln!("Ошибка запуска GUI: {e:#}");
        std::process::exit(1);
    }
}

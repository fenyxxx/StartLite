#![windows_subsystem = "windows"]

mod installer;
mod paths;
mod registry_store;
mod shell_restore;
mod shortcut;
mod uninstaller;

use windows::core::{w, PCWSTR};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
};

use crate::installer::Installer;
use crate::uninstaller::Uninstaller;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let silent = args.iter().any(|arg| arg == "/silent" || arg == "/S");
    let uninstall = args.iter().any(|arg| arg == "/uninstall");
    let from_temp = args.iter().any(|arg| arg == "/fromtemp");

    if uninstall {
        run_uninstall(silent, from_temp);
    } else {
        run_install(silent);
    }
}

fn run_install(silent: bool) {
    if !silent && !confirm("Установить StartLite для текущего пользователя?") {
        return;
    }
    match Installer::install() {
        Ok(()) => {
            if !silent {
                info("StartLite установлен и запущен.\n\nМеню открывается кнопкой «Пуск» или клавишей Win.\nЕсли панель задач пропадёт, нажмите Ctrl+Alt+Shift+Esc.");
            }
        }
        Err(error) => fail(&error),
    }
}

fn run_uninstall(silent: bool, from_temp: bool) {
    if !from_temp {
        match Uninstaller::relaunch_from_temp(silent) {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => {
                fail(&error);
                return;
            }
        }
    }
    if !silent && !confirm("Удалить StartLite и вернуть обычную панель задач Windows?") {
        return;
    }
    match Uninstaller::uninstall() {
        Ok(()) => {
            if !silent {
                info("StartLite удалён. Системная панель задач снова доступна.");
            }
        }
        Err(error) => fail(&error),
    }
}

fn confirm(text: &str) -> bool {
    message(text, MB_YESNO | MB_ICONQUESTION) == IDYES.0
}

fn info(text: &str) {
    let _ = message(text, MB_OK | MB_ICONINFORMATION);
}

fn fail(text: &str) {
    let _ = message(text, MB_OK | MB_ICONERROR);
}

fn message(text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    let wide = to_wide(text);
    unsafe { MessageBoxW(None, PCWSTR(wide.as_ptr()), w!("StartLite"), flags).0 }
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

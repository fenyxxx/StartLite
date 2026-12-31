#![windows_subsystem = "windows"]

mod autostart;
mod battery_flyout;
mod button_window;
mod file_search;
mod flyout_place;
mod popup_place;
mod preview_card;
mod power_action;
mod power_menu;
mod menu_theme;
mod program_catalog;
mod running_apps;
mod shell_icon;
mod shell_taskbar;
mod start_menu_model;
mod menu_animation;
mod start_menu_item_menu;
mod start_menu_window;
mod toast_activation;
mod taskbar_button;
mod taskbar_button_menu;
mod taskbar_pins;
mod taskbar_tip;
mod taskbar_window;
mod tray_app;
mod tray_color;
mod tray_icons;
mod tray_layout;
mod tray_system_icons;
mod win_key_hook;
mod window_picker;
mod window_preview;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn show_error(text: &str) {
    let wide = to_wide(text);
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(wide.as_ptr()),
            w!("StartLite"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn main() {
    let mutex = unsafe { CreateMutexW(None, true, w!("Local\\StartLiteSingleInstance")) };
    let mutex = match mutex {
        Ok(handle) => handle,
        Err(error) => {
            show_error(&format!("Не удалось создать блокировку экземпляра: {error}"));
            return;
        }
    };

    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(mutex);
        }
        return;
    }

    if let Err(error) = autostart::Autostart::ensure_first_run() {
        show_error(&format!("Не удалось настроить автозапуск: {error}"));
    }

    if let Err(error) = tray_app::TrayApp::run() {
        show_error(&error);
    }

    unsafe {
        let _ = CloseHandle(mutex);
    }
}

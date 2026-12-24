use windows::core::w;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{SetWindowRgn, HRGN};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetSystemMetrics, GetWindowRect, GetWindowTextW,
    ShowWindow, SM_CYSCREEN, SW_SHOW,
};

pub struct ShellRestore;

impl ShellRestore {
    pub fn restore() {
        unsafe {
            if let Ok(shell) = FindWindowW(w!("Shell_TrayWnd"), None) {
                let _ = SetWindowRgn(shell, HRGN::default(), true);
                let _ = ShowWindow(shell, SW_SHOW);
            }
            if let Ok(shell) = FindWindowW(w!("Shell_SecondaryTrayWnd"), None) {
                let _ = ShowWindow(shell, SW_SHOW);
            }
            let _ = EnumWindows(Some(restore_start_button), LPARAM(0));
        }
    }
}

unsafe extern "system" fn restore_start_button(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    if is_system_start_button(hwnd) {
        let _ = SetWindowRgn(hwnd, HRGN::default(), true);
    }
    BOOL(1)
}

unsafe fn is_system_start_button(hwnd: HWND) -> bool {
    let class_name = window_class(hwnd);
    let title = window_title(hwnd);
    let named_start = class_name == "Start"
        || (class_name == "Button" && (title == "Пуск" || title.eq_ignore_ascii_case("Start")));
    if !named_start {
        return false;
    }
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return false;
    }
    let screen_height = GetSystemMetrics(SM_CYSCREEN);
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    rect.bottom >= screen_height - 4 && width > 20 && width < 140 && height > 20 && height < 120
}

unsafe fn window_class(hwnd: HWND) -> String {
    let mut buffer = [0u16; 64];
    let read = GetClassNameW(hwnd, &mut buffer);
    if read <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buffer[..read as usize])
    }
}

unsafe fn window_title(hwnd: HWND) -> String {
    let mut buffer = [0u16; 64];
    let read = GetWindowTextW(hwnd, &mut buffer);
    if read <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buffer[..read as usize])
    }
}

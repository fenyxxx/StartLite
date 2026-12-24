use windows::core::w;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn, HRGN};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetSystemMetrics, GetWindowRect,
    GetWindowTextW, IsWindowVisible, ShowWindow, SM_CYSCREEN, SW_HIDE, SW_SHOW,
};

pub struct ShellTaskbar;

#[derive(Clone, Copy)]
pub struct TrayArea {
    pub left: i32,
    pub top: i32,
    pub height: i32,
}

impl ShellTaskbar {
    pub fn hide() {
        set_visible(false);
    }

    pub fn show() {
        clear_region();
        set_visible(true);
        set_system_start_visible(true);
    }

    pub fn show_tray_only() -> Option<TrayArea> {
        set_visible(true);
        set_system_start_visible(false);
        clip_to_tray()
    }

    pub fn clip_from(left: i32) -> Option<TrayArea> {
        set_visible(true);
        set_system_start_visible(false);
        clip_shell(left)
    }

    pub fn tray_metrics() -> Option<TrayArea> {
        unsafe {
            let shell = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
            let tray = FindWindowExW(shell, None, w!("TrayNotifyWnd"), None).ok()?;
            let mut shell_rect = RECT::default();
            let mut tray_rect = RECT::default();
            let _ = GetWindowRect(shell, &mut shell_rect);
            let _ = GetWindowRect(tray, &mut tray_rect);
            if tray_rect.right <= tray_rect.left {
                return None;
            }
            Some(TrayArea {
                left: tray_rect.left,
                top: shell_rect.top,
                height: shell_rect.bottom - shell_rect.top,
            })
        }
    }

    pub fn is_visible() -> bool {
        unsafe {
            FindWindowW(w!("Shell_TrayWnd"), None)
                .map(|hwnd| IsWindowVisible(hwnd).as_bool())
                .unwrap_or(false)
        }
    }
}

fn clip_to_tray() -> Option<TrayArea> {
    let metrics = ShellTaskbar::tray_metrics()?;
    clip_shell(metrics.left)
}

fn clip_shell(left: i32) -> Option<TrayArea> {
    unsafe {
        let shell = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        let mut shell_rect = RECT::default();
        let _ = GetWindowRect(shell, &mut shell_rect);
        let clip_left = left.clamp(shell_rect.left, shell_rect.right - 1);
        let region = CreateRectRgn(
            clip_left - shell_rect.left,
            0,
            shell_rect.right - shell_rect.left,
            shell_rect.bottom - shell_rect.top,
        );
        let _ = SetWindowRgn(shell, region, true);
        Some(TrayArea {
            left: clip_left,
            top: shell_rect.top,
            height: shell_rect.bottom - shell_rect.top,
        })
    }
}

fn clear_region() {
    unsafe {
        if let Ok(shell) = FindWindowW(w!("Shell_TrayWnd"), None) {
            let _ = SetWindowRgn(shell, HRGN::default(), true);
        }
    }
}

fn set_system_start_visible(visible: bool) {
    unsafe {
        let _ = EnumWindows(Some(enum_start_button), LPARAM(visible as isize));
    }
}

unsafe extern "system" fn enum_start_button(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if is_system_start_button(hwnd) {
        if lparam.0 != 0 {
            let _ = SetWindowRgn(hwnd, HRGN::default(), true);
        } else {
            let region = CreateRectRgn(0, 0, 0, 0);
            let _ = SetWindowRgn(hwnd, region, true);
        }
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

fn set_visible(visible: bool) {
    let command = if visible { SW_SHOW } else { SW_HIDE };
    unsafe {
        if let Ok(hwnd) = FindWindowW(w!("Shell_TrayWnd"), None) {
            let _ = ShowWindow(hwnd, command);
        }
        if let Ok(hwnd) = FindWindowW(w!("Shell_SecondaryTrayWnd"), None) {
            let _ = ShowWindow(hwnd, command);
        }
    }
}

#[allow(dead_code)]
fn unused_hwnd(_: HWND) {}

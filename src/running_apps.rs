use std::path::PathBuf;

use windows::core::PWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, mouse_event, SetFocus, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, SetCursorPos, SetForegroundWindow, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, GW_OWNER, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_MINIMIZE, SW_RESTORE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

#[derive(Clone)]
pub struct RunningApp {
    pub hwnd: HWND,
    pub title: String,
    pub path: PathBuf,
}

pub struct RunningApps;

impl RunningApps {
    pub fn list() -> Vec<RunningApp> {
        let mut apps = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut apps as *mut Vec<RunningApp> as isize));
        }
        apps
    }

    pub fn focus(hwnd: HWND) {
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            force_foreground(hwnd);
        }
    }

    pub fn close(hwnd: HWND) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            );
        }
    }

    pub fn focus_label(label: &str) -> bool {
        let needle = normalize(label);
        if needle.is_empty() {
            return false;
        }
        let matched = Self::list().into_iter().find(|app| app_matches(app, &needle));
        if let Some(app) = matched {
            Self::focus(app.hwnd);
            true
        } else {
            false
        }
    }

    pub fn activate(hwnd: HWND) {
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                force_foreground(hwnd);
                return;
            }
            let foreground = GetForegroundWindow();
            if foreground == hwnd {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            } else {
                force_foreground(hwnd);
            }
        }
    }
}

unsafe fn force_foreground(hwnd: HWND) {
    let foreground = GetForegroundWindow();
    if foreground == hwnd {
        let _ = BringWindowToTop(hwnd);
        return;
    }
    let current = GetCurrentThreadId();
    let foreground_thread = thread_of(foreground);
    let target_thread = thread_of(hwnd);
    attach(current, foreground_thread, true);
    attach(current, target_thread, true);
    let _ = BringWindowToTop(hwnd);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetFocus(hwnd);
    attach(current, target_thread, false);
    attach(current, foreground_thread, false);
    if GetForegroundWindow() != hwnd {
        keybd_event(VK_MENU.0 as u8, 0, Default::default(), 0);
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }
    if GetForegroundWindow() != hwnd {
        raise_and_click(hwnd);
    }
}

unsafe fn raise_and_click(hwnd: HWND) {
    let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let was_topmost = style & WS_EX_TOPMOST.0 != 0;
    if !was_topmost {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    click_caption(hwnd);
    if !was_topmost {
        clear_topmost(hwnd);
    }
    if GetForegroundWindow() != hwnd {
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }
}

unsafe fn clear_topmost(hwnd: HWND) {
    for _ in 0..4 {
        let _ = SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if style & WS_EX_TOPMOST.0 == 0 {
            return;
        }
    }
}

unsafe fn click_caption(hwnd: HWND) {
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return;
    }
    if rect.right - rect.left < 40 || rect.bottom - rect.top < 24 {
        return;
    }
    let mut cursor = POINT::default();
    let _ = GetCursorPos(&mut cursor);
    let x = (rect.left + 80).clamp(rect.left + 16, (rect.right - 80).max(rect.left + 16));
    let y = (rect.top + 16).clamp(8, (rect.bottom - 8).max(8));
    let _ = SetCursorPos(x, y);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    let _ = SetCursorPos(cursor.x, cursor.y);
}

fn app_matches(app: &RunningApp, needle: &str) -> bool {
    let stem = app
        .path
        .file_stem()
        .and_then(|name| name.to_str())
        .map(normalize)
        .unwrap_or_default();
    let title = normalize(&app.title);
    stem == needle || title.contains(needle) || (stem.len() >= 4 && needle.contains(&stem))
}

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect()
}

unsafe fn thread_of(hwnd: HWND) -> u32 {
    if hwnd.0.is_null() {
        0
    } else {
        GetWindowThreadProcessId(hwnd, None)
    }
}

fn attach(current: u32, other: u32, enable: bool) {
    if other != 0 && other != current {
        unsafe {
            let _ = AttachThreadInput(current, other, enable);
        }
    }
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let apps = &mut *(lparam.0 as *mut Vec<RunningApp>);
    if let Some(app) = read_app(hwnd) {
        apps.push(app);
    }
    BOOL(1)
}

unsafe fn read_app(hwnd: HWND) -> Option<RunningApp> {
    let iconic = IsIconic(hwnd).as_bool();
    if (!IsWindowVisible(hwnd).as_bool() && !iconic) || is_cloaked(hwnd) {
        return None;
    }
    if GetWindow(hwnd, GW_OWNER).ok().is_some_and(|owner| !owner.0.is_null()) {
        return None;
    }
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if ex_style & WS_EX_TOOLWINDOW.0 != 0 {
        return None;
    }
    let class_name = class_name(hwnd);
    if class_name.starts_with("StartLite")
        || class_name.starts_with("$$$")
        || class_name.contains("UAP Dummy")
        || class_name == "Shell_TrayWnd"
        || class_name == "Progman"
        || class_name == "Dwm"
    {
        return None;
    }
    let title = window_title(hwnd)?;
    if title.is_empty() {
        return None;
    }
    let path = process_path(hwnd).unwrap_or_default();
    if path.as_os_str().is_empty() {
        return None;
    }
    let mut rect = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect);
    if !iconic && (rect.right - rect.left < 40 || rect.bottom - rect.top < 40) {
        return None;
    }
    Some(RunningApp { hwnd, title, path })
}

unsafe fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut _,
        std::mem::size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
}

unsafe fn window_title(hwnd: HWND) -> Option<String> {
    let length = GetWindowTextLengthW(hwnd);
    if length <= 0 {
        return None;
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let read = GetWindowTextW(hwnd, &mut buffer);
    if read <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buffer[..read as usize]))
}

unsafe fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 128];
    let read = GetClassNameW(hwnd, &mut buffer);
    if read <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buffer[..read as usize])
    }
}

unsafe fn process_path(hwnd: HWND) -> Option<PathBuf> {
    let mut process_id = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    if process_id == 0 {
        return None;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
    let mut buffer = [0u16; 512];
    let mut size = buffer.len() as u32;
    let ok = QueryFullProcessImageNameW(
        process,
        PROCESS_NAME_WIN32,
        PWSTR(buffer.as_mut_ptr()),
        &mut size,
    );
    let _ = windows::Win32::Foundation::CloseHandle(process);
    if ok.is_err() || size == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..size as usize])))
}

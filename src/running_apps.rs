use std::path::PathBuf;

use windows::core::PWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, GWL_EXSTYLE,
    GW_OWNER, SW_MINIMIZE, SW_RESTORE, WS_EX_TOOLWINDOW,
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
            let _ = SetForegroundWindow(hwnd);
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

    pub fn activate(hwnd: HWND) {
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
                return;
            }
            let foreground = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
            if foreground == hwnd {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            } else {
                let _ = SetForegroundWindow(hwnd);
            }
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

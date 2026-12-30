use std::sync::Mutex;

use windows::core::{w, BSTR, VARIANT};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_ClassNamePropertyId,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, FindWindowExW, FindWindowW, GetWindowRect, PostMessageW, SetForegroundWindow,
    SetWindowPos, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, HHOOK, HWND_TOPMOST,
    MSLLHOOKSTRUCT, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOWNORMAL, WH_MOUSE_LL, WM_APP,
    WM_LBUTTONDOWN, WM_LBUTTONUP,
};

pub const WM_STARTLITE_TRAY_ICON: u32 = WM_APP + 80;

const ICON_NETWORK: usize = 1;
const ICON_VOLUME: usize = 2;
const ICON_BATTERY: usize = 3;

static TARGET_HWND: Mutex<isize> = Mutex::new(0);
static HOOK_HANDLE: Mutex<isize> = Mutex::new(0);
static ICONS: Mutex<IconRects> = Mutex::new(IconRects::empty());
static PRESSED: Mutex<usize> = Mutex::new(0);

#[derive(Clone, Copy)]
struct IconRects {
    network: RECT,
    volume: RECT,
    battery: RECT,
}

impl IconRects {
    const fn empty() -> Self {
        Self {
            network: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            volume: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            battery: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
        }
    }
}

pub struct TraySystemIcons {
    hook: HHOOK,
    installed: bool,
}

impl TraySystemIcons {
    pub fn install(hwnd: HWND) -> Result<Self, String> {
        if let Ok(mut target) = TARGET_HWND.lock() {
            *target = hwnd.0 as isize;
        }
        refresh();
        let hook = unsafe {
            SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), None, 0)
                .map_err(|error| format!("Не удалось разделить значки трея: {error}"))?
        };
        if let Ok(mut handle) = HOOK_HANDLE.lock() {
            *handle = hook.0 as isize;
        }
        Ok(Self {
            hook,
            installed: true,
        })
    }

    pub fn refresh() {
        refresh();
    }

    pub fn open(kind: usize) {
        match kind {
            ICON_NETWORK => open_target(w!("ms-availablenetworks:")),
            ICON_VOLUME => open_volume(),
            ICON_BATTERY => {
                open_target(w!("ms-settings:batterysaver"));
                focus_settings();
            }
            _ => {}
        }
    }

    pub fn uninstall(&mut self) {
        if !self.installed {
            return;
        }
        unsafe {
            let _ = UnhookWindowsHookEx(self.hook);
        }
        if let Ok(mut handle) = HOOK_HANDLE.lock() {
            *handle = 0;
        }
        self.installed = false;
    }
}

impl Drop for TraySystemIcons {
    fn drop(&mut self) {
        self.uninstall();
    }
}

fn refresh() {
    if let Some(rects) = read_icon_rects() {
        if let Ok(mut icons) = ICONS.lock() {
            *icons = rects;
        }
    }
}

fn read_icon_rects() -> Option<IconRects> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let shell = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        let root = automation.ElementFromHandle(shell).ok()?;
        let mut rects = IconRects::empty();
        rects.network = find_class(&automation, &root, "SystemTray.AccentButton").unwrap_or(rects.network);
        rects.volume =
            find_class(&automation, &root, "SystemTray.OmniButtonCenter").unwrap_or(rects.volume);
        rects.battery =
            find_class(&automation, &root, "SystemTray.OmniButtonRight").unwrap_or(rects.battery);
        if rect_width(rects.volume) <= 0 || rect_width(rects.battery) <= 0 {
            return None;
        }
        if rect_width(rects.network) <= 0 {
            rects.network = network_left_of_volume(rects.volume);
        }
        Some(rects)
    }
}

unsafe fn find_class(
    automation: &IUIAutomation,
    root: &windows::Win32::UI::Accessibility::IUIAutomationElement,
    class_name: &str,
) -> Option<RECT> {
    let class = VARIANT::from(BSTR::from(class_name));
    let condition = automation
        .CreatePropertyCondition(UIA_ClassNamePropertyId, &class)
        .ok()?;
    let element = root.FindFirst(TreeScope_Descendants, &condition).ok()?;
    element.CurrentBoundingRectangle().ok()
}

fn network_left_of_volume(volume: RECT) -> RECT {
    RECT {
        left: volume.left - rect_width(volume).max(36),
        top: volume.top,
        right: volume.left,
        bottom: volume.bottom,
    }
}

fn rect_width(rect: RECT) -> i32 {
    rect.right - rect.left
}

fn hit_icon(x: i32, y: i32) -> usize {
    let Ok(icons) = ICONS.lock() else {
        return 0;
    };
    if contains(icons.network, x, y) {
        ICON_NETWORK
    } else if contains(icons.volume, x, y) {
        ICON_VOLUME
    } else if contains(icons.battery, x, y) {
        ICON_BATTERY
    } else {
        0
    }
}

fn contains(rect: RECT, x: i32, y: i32) -> bool {
    rect_width(rect) > 0 && x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wparam.0 as u32;
        if message == WM_LBUTTONDOWN || message == WM_LBUTTONUP {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let hit = hit_icon(info.pt.x, info.pt.y);
            if message == WM_LBUTTONDOWN && hit != 0 {
                if let Ok(mut pressed) = PRESSED.lock() {
                    *pressed = hit;
                }
                return LRESULT(1);
            }
            if message == WM_LBUTTONUP {
                let pressed = PRESSED.lock().map(|value| *value).unwrap_or(0);
                if pressed != 0 {
                    if let Ok(mut slot) = PRESSED.lock() {
                        *slot = 0;
                    }
                    let hwnd = HWND(TARGET_HWND.lock().map(|value| *value).unwrap_or(0) as *mut _);
                    if !hwnd.0.is_null() {
                        let _ = PostMessageW(
                            hwnd,
                            WM_STARTLITE_TRAY_ICON,
                            WPARAM(pressed),
                            LPARAM(0),
                        );
                    }
                    return LRESULT(1);
                }
                if hit != 0 {
                    return LRESULT(1);
                }
            }
        }
    }
    let handle = HOOK_HANDLE.lock().map(|value| *value).unwrap_or(0);
    CallNextHookEx(HHOOK(handle as *mut _), code, wparam, lparam)
}

fn open_target(target: windows::core::PCWSTR) {
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            target,
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn open_volume() {
    let path = volume_mixer_path();
    let wide = to_wide(&path);
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            windows::core::PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
    place_volume_mixer();
}

fn volume_mixer_path() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    format!("{root}\\System32\\SndVol.exe")
}

fn focus_settings() {
    unsafe {
        for _ in 0..12 {
            if let Some(hwnd) = enum_settings_window() {
                raise_window(hwnd);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

unsafe fn enum_settings_window() -> Option<HWND> {
    let mut found = HWND::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
        Some(enum_settings_proc),
        LPARAM(&mut found as *mut HWND as isize),
    );
    if found.0.is_null() {
        None
    } else {
        Some(found)
    }
}

unsafe extern "system" fn enum_settings_proc(
    hwnd: HWND,
    lparam: LPARAM,
) -> windows::Win32::Foundation::BOOL {
    let title = window_title(hwnd);
    let settings = title == "Параметры" || title == "Settings";
    if settings && windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() {
        let slot = &mut *(lparam.0 as *mut HWND);
        *slot = hwnd;
        return windows::Win32::Foundation::BOOL(0);
    }
    windows::Win32::Foundation::BOOL(1)
}

fn place_volume_mixer() {
    unsafe {
        let Some(hwnd) = find_volume_mixer() else {
            return;
        };
        let tray = FindWindowW(w!("Shell_TrayWnd"), None).ok();
        let notify = tray.and_then(|shell| FindWindowExW(shell, None, w!("TrayNotifyWnd"), None).ok());
        let mut anchor = RECT::default();
        if let Some(notify) = notify {
            let _ = GetWindowRect(notify, &mut anchor);
        }
        let mut mixer = RECT::default();
        let _ = GetWindowRect(hwnd, &mut mixer);
        let width = (mixer.right - mixer.left).max(1);
        let height = (mixer.bottom - mixer.top).max(1);
        let x = (anchor.right - width - 12).max(0);
        let y = (anchor.top - height - 8).max(0);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        raise_window(hwnd);
    }
}

fn raise_window(hwnd: HWND) {
    unsafe {
        let foreground = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
        let mut foreground_pid = 0u32;
        let foreground_thread = windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
            foreground,
            Some(&mut foreground_pid),
        );
        let current = windows::Win32::System::Threading::GetCurrentThreadId();
        let _ = windows::Win32::System::Threading::AttachThreadInput(current, foreground_thread, true);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = windows::Win32::UI::WindowsAndMessaging::BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = windows::Win32::System::Threading::AttachThreadInput(current, foreground_thread, false);
    }
}

fn find_volume_mixer() -> Option<HWND> {
    unsafe {
        for _ in 0..8 {
            if let Some(hwnd) = enum_volume_mixer() {
                return Some(hwnd);
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        None
    }
}

unsafe fn enum_volume_mixer() -> Option<HWND> {
    let mut found = HWND::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
        Some(enum_volume_proc),
        LPARAM(&mut found as *mut HWND as isize),
    );
    if found.0.is_null() {
        None
    } else {
        Some(found)
    }
}

unsafe extern "system" fn enum_volume_proc(hwnd: HWND, lparam: LPARAM) -> windows::Win32::Foundation::BOOL {
    let title = window_title(hwnd);
    let volume = title.contains("громкост") || title.to_lowercase().contains("volume");
    if volume && windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() {
        let slot = &mut *(lparam.0 as *mut HWND);
        *slot = hwnd;
        return windows::Win32::Foundation::BOOL(0);
    }
    windows::Win32::Foundation::BOOL(1)
}

unsafe fn window_title(hwnd: HWND) -> String {
    let mut buffer = [0u16; 128];
    let read = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut buffer);
    if read <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buffer[..read as usize])
    }
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

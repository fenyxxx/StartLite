use std::sync::Mutex;

use windows::core::{BSTR, VARIANT};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_ClassNamePropertyId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
    KillTimer, PostMessageW, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, WindowFromPoint,
    GA_ROOT, HHOOK, MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_APP, WM_LBUTTONUP,
};

use crate::running_apps::RunningApps;

pub const WM_STARTLITE_TOAST_CLICK: u32 = WM_APP + 70;
pub const TIMER_TOAST: usize = 9;

static TARGET_HWND: Mutex<isize> = Mutex::new(0);
static PENDING_APP: Mutex<Option<String>> = Mutex::new(None);
static HOOK_HANDLE: Mutex<isize> = Mutex::new(0);

pub struct ToastActivation {
    hook: HHOOK,
    installed: bool,
}

impl ToastActivation {
    pub fn install(hwnd: HWND) -> Result<Self, String> {
        if let Ok(mut target) = TARGET_HWND.lock() {
            *target = hwnd.0 as isize;
        }
        let hook = unsafe {
            SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), None, 0)
                .map_err(|error| format!("Не удалось следить за уведомлениями: {error}"))?
        };
        if let Ok(mut handle) = HOOK_HANDLE.lock() {
            *handle = hook.0 as isize;
        }
        Ok(Self {
            hook,
            installed: true,
        })
    }

    pub fn note_click(hwnd: HWND, x: i32, y: i32) {
        let Some(label) = toast_app_at(x, y) else {
            return;
        };
        if let Ok(mut pending) = PENDING_APP.lock() {
            *pending = Some(label);
        }
        unsafe {
            let _ = SetTimer(hwnd, TIMER_TOAST, 450, None);
        }
    }

    pub fn finish(hwnd: HWND) {
        unsafe {
            let _ = KillTimer(hwnd, TIMER_TOAST);
        }
        let label = PENDING_APP.lock().ok().and_then(|mut pending| pending.take());
        let Some(label) = label else {
            return;
        };
        if notification_holds_focus() {
            let _ = RunningApps::focus_label(&label);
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

impl Drop for ToastActivation {
    fn drop(&mut self) {
        self.uninstall();
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 as u32 == WM_LBUTTONUP {
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let hwnd = HWND(TARGET_HWND.lock().map(|value| *value).unwrap_or(0) as *mut _);
        if !hwnd.0.is_null() {
            let _ = PostMessageW(
                hwnd,
                WM_STARTLITE_TOAST_CLICK,
                WPARAM(info.pt.x as usize),
                LPARAM(info.pt.y as isize),
            );
        }
    }
    let handle = HOOK_HANDLE.lock().map(|value| *value).unwrap_or(0);
    CallNextHookEx(HHOOK(handle as *mut _), code, wparam, lparam)
}

fn toast_app_at(x: i32, y: i32) -> Option<String> {
    unsafe {
        let hit = WindowFromPoint(POINT { x, y });
        if hit.0.is_null() {
            return None;
        }
        let root = GetAncestor(hit, GA_ROOT);
        let window = if root.0.is_null() { hit } else { root };
        if !is_notification_window(window) {
            return None;
        }
        let mut rect = RECT::default();
        if GetWindowRect(window, &mut rect).is_err() {
            return None;
        }
        if x >= rect.right - 170 {
            return None;
        }
        toast_app_name(window)
    }
}

fn notification_holds_focus() -> bool {
    unsafe { is_notification_window(GetForegroundWindow()) }
}

unsafe fn is_notification_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let class_name = class_name(hwnd);
    if class_name != "Windows.UI.Core.CoreWindow" {
        return false;
    }
    let title = window_title(hwnd);
    title == "Новое уведомление" || title == "New notification"
}

fn toast_app_name(hwnd: HWND) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let root = automation.ElementFromHandle(hwnd).ok()?;
        let class_name = VARIANT::from(BSTR::from("FlexibleToastView"));
        let condition = automation
            .CreatePropertyCondition(UIA_ClassNamePropertyId, &class_name)
            .ok()?;
        let toast = root.FindFirst(TreeScope_Descendants, &condition).ok()?;
        let name = toast.CurrentName().ok()?.to_string();
        app_label(&name)
    }
}

fn app_label(name: &str) -> Option<String> {
    let markers = [" от ", " from "];
    for marker in markers {
        if let Some(index) = name.find(marker) {
            let rest = &name[index + marker.len()..];
            let label = rest.split(',').next().unwrap_or(rest).trim();
            if !label.is_empty() {
                return Some(label.to_string());
            }
        }
    }
    None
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

unsafe fn window_title(hwnd: HWND) -> String {
    let mut buffer = [0u16; 128];
    let read = GetWindowTextW(hwnd, &mut buffer);
    if read <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buffer[..read as usize])
    }
}

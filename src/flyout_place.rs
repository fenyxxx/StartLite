use windows::core::w;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetSystemMetrics, GetWindowRect, SetWindowPos, HWND_TOPMOST, SM_CXSCREEN,
    SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW,
};

pub struct FlyoutPlace;

impl FlyoutPlace {
    pub fn bottom_right(width: i32, height: i32) -> (i32, i32) {
        let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
        let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1);
        let top = taskbar_top().unwrap_or(screen_h);
        let margin = 12;
        let x = (screen_w - width - margin).max(0);
        let y = (top - height - 8).max(0);
        (x, y)
    }

    pub fn move_bottom_right(hwnd: HWND) {
        unsafe {
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                return;
            }
            let width = (rect.right - rect.left).max(1);
            let height = (rect.bottom - rect.top).max(1);
            let (x, y) = Self::bottom_right(width, height);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

fn taskbar_top() -> Option<i32> {
    unsafe {
        let bar = FindWindowW(w!("StartLiteTaskbarWindow"), w!("StartLiteTaskbar")).ok()?;
        let mut rect = RECT::default();
        GetWindowRect(bar, &mut rect).ok()?;
        Some(rect.top)
    }
}

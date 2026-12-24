use windows::core::w;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetCursorPos, GetWindowRect};

pub struct PopupPlace {
    pub x: i32,
    pub y: i32,
    pub bottom_align: bool,
}

impl PopupPlace {
    pub fn at_cursor() -> Self {
        let mut point = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut point);
        }
        let Some(bar_top) = taskbar_top() else {
            return Self {
                x: point.x,
                y: point.y,
                bottom_align: false,
            };
        };
        if point.y >= bar_top {
            return Self {
                x: point.x,
                y: bar_top,
                bottom_align: true,
            };
        }
        if point.y + 48 >= bar_top {
            return Self {
                x: point.x,
                y: point.y,
                bottom_align: true,
            };
        }
        Self {
            x: point.x,
            y: point.y,
            bottom_align: false,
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

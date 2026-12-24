use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, FillRect, SelectObject,
    SetBkMode, SetTextColor, FW_NORMAL, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const CLASS_NAME: PCWSTR = w!("StartLiteTaskbarTip");

pub struct TaskbarTip {
    hwnd: HWND,
}

struct TipState {
    text: String,
}

impl TaskbarTip {
    pub fn create() -> Result<Self, String> {
        register_class()?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                CLASS_NAME,
                w!(""),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
            .map_err(|error| format!("Не удалось создать подсказку: {error}"))?
        };
        let state = Box::new(TipState { text: String::new() });
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        }
        Ok(Self { hwnd })
    }

    pub fn show(&self, text: &str, x: i32, y: i32, scale: f32) {
        let width = ((text.chars().count() as i32) * px(8, scale) + px(24, scale)).clamp(px(80, scale), px(360, scale));
        let height = px(28, scale);
        unsafe {
            if let Some(state) = state_mut(self.hwnd) {
                state.text = text.to_string();
            }
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y - height - px(6, scale),
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn hide_hwnd(hwnd: HWND) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }

    pub fn show_hwnd(hwnd: HWND, text: &str, x: i32, y: i32, scale: f32) {
        let tip = Self { hwnd };
        tip.show(text, x, y, scale);
        std::mem::forget(tip);
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

impl Drop for TaskbarTip {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut TipState;
                if !ptr.is_null() {
                    SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(ptr));
                }
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn px(value: i32, scale: f32) -> i32 {
    (value as f32 * scale).round() as i32
}

fn register_class() -> Result<(), String> {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(tip_proc),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&class) };
    if atom == 0 {
        let error = unsafe { windows::Win32::Foundation::GetLastError() };
        if error.0 != 1410 {
            return Err(format!("RegisterClassW подсказки вернул код {}", error.0));
        }
    }
    Ok(())
}

unsafe extern "system" fn tip_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == windows::Win32::UI::WindowsAndMessaging::WM_PAINT {
        paint(hwnd);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let brush = CreateSolidBrush(COLORREF(0x002B2B2B));
    let _ = FillRect(hdc, &rect, brush);
    let _ = DeleteObject(brush);
    let font = CreateFontW(
        -16, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, 1, 0, 0, 0, 0, w!("Segoe UI"),
    );
    let old = SelectObject(hdc, font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(0x00FFFFFF));
    if let Some(state) = state_mut(hwnd) {
        let mut text: Vec<u16> = state.text.encode_utf16().collect();
        let mut text_rect = RECT {
            left: 10,
            top: 0,
            right: rect.right - 8,
            bottom: rect.bottom,
        };
        let _ = windows::Win32::Graphics::Gdi::DrawTextW(
            hdc,
            &mut text,
            &mut text_rect,
            windows::Win32::Graphics::Gdi::DT_LEFT
                | windows::Win32::Graphics::Gdi::DT_VCENTER
                | windows::Win32::Graphics::Gdi::DT_SINGLELINE
                | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
        );
    }
    SelectObject(hdc, old);
    let _ = DeleteObject(font);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn state_mut(hwnd: HWND) -> Option<&'static mut TipState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TipState;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

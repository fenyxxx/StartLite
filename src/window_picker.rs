use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, SetBkMode,
    SetTextColor, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, IDC_ARROW, SW_SHOW, WM_DESTROY, WM_LBUTTONUP, WM_PAINT, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::button_window::ButtonWindow;
use crate::running_apps::RunningApps;

const CLASS_NAME: PCWSTR = w!("StartLiteWindowPicker");
const ROW_HEIGHT: i32 = 36;

pub struct WindowPicker;

struct PickerState {
    windows: Vec<ButtonWindow>,
}

impl WindowPicker {
    pub fn show(anchor_x: i32, anchor_y: i32, windows: Vec<ButtonWindow>) {
        if windows.is_empty() {
            return;
        }
        if register_class().is_err() {
            return;
        }
        let height = ROW_HEIGHT * windows.len() as i32 + 8;
        let width = 320;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                CLASS_NAME,
                w!("Окна"),
                WS_POPUP,
                anchor_x,
                (anchor_y - height - 8).max(0),
                width,
                height,
                None,
                None,
                None,
                None,
            )
        };
        let Ok(hwnd) = hwnd else {
            return;
        };
        let state = Box::new(PickerState { windows });
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

fn register_class() -> Result<(), String> {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(picker_proc),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&class) };
    if atom == 0 {
        let error = unsafe { windows::Win32::Foundation::GetLastError() };
        if error.0 != 1410 {
            return Err("picker class".into());
        }
    }
    Ok(())
}

unsafe extern "system" fn picker_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(state) = state_mut(hwnd) {
                let index = ((y - 4) / ROW_HEIGHT).max(0) as usize;
                if let Some(window) = state.windows.get(index) {
                    RunningApps::focus(window.hwnd);
                }
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_ACTIVATE => {
            let active = (wparam.0 & 0xFFFF) as u32;
            if active == 0 {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            free_state(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let brush = CreateSolidBrush(COLORREF(0x00F3F3F3));
    let _ = FillRect(hdc, &rect, brush);
    let _ = DeleteObject(brush);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(0x001A1A1A));
    if let Some(state) = state_mut(hwnd) {
        for (index, window) in state.windows.iter().enumerate() {
            let mut text: Vec<u16> = window.title.encode_utf16().collect();
            let mut row = RECT {
                left: 12,
                top: 4 + index as i32 * ROW_HEIGHT,
                right: rect.right - 8,
                bottom: 4 + (index as i32 + 1) * ROW_HEIGHT,
            };
            let _ = windows::Win32::Graphics::Gdi::DrawTextW(
                hdc,
                &mut text,
                &mut row,
                windows::Win32::Graphics::Gdi::DT_LEFT
                    | windows::Win32::Graphics::Gdi::DT_VCENTER
                    | windows::Win32::Graphics::Gdi::DT_SINGLELINE
                    | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
            );
        }
    }
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn state_mut(hwnd: HWND) -> Option<&'static mut PickerState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PickerState;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe fn free_state(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PickerState;
    if ptr.is_null() {
        return;
    }
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    drop(Box::from_raw(ptr));
}

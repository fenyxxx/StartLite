use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, FillRect, SelectObject,
    SetBkMode, SetTextColor, FW_NORMAL, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, WM_DESTROY, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::button_window::ButtonWindow;
use crate::running_apps::RunningApps;

const CLASS_NAME: PCWSTR = w!("StartLitePreviewCard");
pub const WM_STARTLITE_PREVIEW_FOCUS: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 70;
pub const WM_STARTLITE_PREVIEW_CLOSE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 71;
pub const WM_STARTLITE_PREVIEW_LEAVE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 72;
const WM_MOUSELEAVE: u32 = 0x02A3;

pub struct PreviewCard {
    hwnd: HWND,
    thumbnail: isize,
}

struct CardState {
    owner: HWND,
    source: HWND,
    title: String,
    scale: f32,
    close_hover: bool,
}

impl PreviewCard {
    pub fn open(
        owner: HWND,
        window: &ButtonWindow,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        scale: f32,
    ) -> Option<Self> {
        register_class().ok()?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                CLASS_NAME,
                w!(""),
                WS_POPUP,
                x,
                y,
                width,
                height,
                None,
                None,
                None,
                None,
            )
            .ok()?
        };
        let state = Box::new(CardState {
            owner,
            source: window.hwnd,
            title: window.title.clone(),
            scale,
            close_hover: false,
        });
        let thumbnail = unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            let thumbnail = DwmRegisterThumbnail(hwnd, window.hwnd).unwrap_or(0);
            if thumbnail != 0 {
                update_thumbnail(hwnd, thumbnail, width, height, scale);
            }
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE);
            thumbnail
        };
        Some(Self { hwnd, thumbnail })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for PreviewCard {
    fn drop(&mut self) {
        unsafe {
            if self.thumbnail != 0 {
                let _ = DwmUnregisterThumbnail(self.thumbnail);
            }
            if !self.hwnd.0.is_null() {
                let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut CardState;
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

fn update_thumbnail(hwnd: HWND, thumbnail: isize, width: i32, height: i32, scale: f32) {
    let inset = px(8, scale);
    let title = px(30, scale);
    let props = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
        rcDestination: RECT {
            left: inset,
            top: title,
            right: width - inset,
            bottom: height - inset,
        },
        rcSource: RECT::default(),
        opacity: 255,
        fVisible: BOOL(1),
        fSourceClientAreaOnly: BOOL(0),
    };
    unsafe {
        let _ = DwmUpdateThumbnailProperties(thumbnail, &props);
        let _ = hwnd;
    }
}

fn register_class() -> Result<(), String> {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(card_proc),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&class) };
    if atom == 0 {
        let error = unsafe { windows::Win32::Foundation::GetLastError() };
        if error.0 != 1410 {
            return Err("preview class".into());
        }
    }
    Ok(())
}

unsafe extern "system" fn card_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(state) = state_mut(hwnd) {
                let hover = close_hit(hwnd, state.scale, x, y);
                if hover != state.close_hover {
                    state.close_hover = hover;
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
                }
            }
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut track);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(state) = state_mut(hwnd) {
                state.close_hover = false;
                let _ = PostMessageW(state.owner, WM_STARTLITE_PREVIEW_LEAVE, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(state) = state_mut(hwnd) {
                if close_hit(hwnd, state.scale, x, y) {
                    RunningApps::close(state.source);
                    let _ = PostMessageW(
                        state.owner,
                        WM_STARTLITE_PREVIEW_CLOSE,
                        WPARAM(state.source.0 as usize),
                        LPARAM(0),
                    );
                } else {
                    RunningApps::focus(state.source);
                    let _ = PostMessageW(state.owner, WM_STARTLITE_PREVIEW_FOCUS, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn close_hit(hwnd: HWND, scale: f32, x: i32, y: i32) -> bool {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    let size = px(22, scale);
    let left = rect.right - size - px(6, scale);
    x >= left && x <= left + size && y >= px(4, scale) && y <= px(4, scale) + size
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let brush = CreateSolidBrush(COLORREF(0x00F7F7F7));
    let _ = FillRect(hdc, &rect, brush);
    let _ = DeleteObject(brush);
    let border = RECT {
        left: 0,
        top: 0,
        right: rect.right,
        bottom: 1,
    };
    let edge = CreateSolidBrush(COLORREF(0x00C8C8C8));
    let _ = FillRect(hdc, &border, edge);
    let _ = DeleteObject(edge);
    if let Some(state) = state_mut(hwnd) {
        let font = CreateFontW(
            -px(14, state.scale),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(hdc, font);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, COLORREF(0x001A1A1A));
        let mut text: Vec<u16> = state.title.encode_utf16().collect();
        let mut title = RECT {
            left: px(10, state.scale),
            top: 0,
            right: rect.right - px(32, state.scale),
            bottom: px(30, state.scale),
        };
        let _ = windows::Win32::Graphics::Gdi::DrawTextW(
            hdc,
            &mut text,
            &mut title,
            windows::Win32::Graphics::Gdi::DT_LEFT
                | windows::Win32::Graphics::Gdi::DT_VCENTER
                | windows::Win32::Graphics::Gdi::DT_SINGLELINE
                | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
        );
        SelectObject(hdc, old);
        let _ = DeleteObject(font);

        let size = px(22, state.scale);
        let close = RECT {
            left: rect.right - size - px(6, state.scale),
            top: px(4, state.scale),
            right: rect.right - px(6, state.scale),
            bottom: px(4, state.scale) + size,
        };
        if state.close_hover {
            let hover = CreateSolidBrush(COLORREF(0x00D0D0F0));
            let _ = FillRect(hdc, &close, hover);
            let _ = DeleteObject(hover);
        }
        let _ = SetTextColor(hdc, COLORREF(0x00202020));
        let mut mark: Vec<u16> = "×".encode_utf16().collect();
        let mut close_text = close;
        let close_font = CreateFontW(
            -px(16, state.scale),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(hdc, close_font);
        let _ = windows::Win32::Graphics::Gdi::DrawTextW(
            hdc,
            &mut mark,
            &mut close_text,
            windows::Win32::Graphics::Gdi::DT_CENTER
                | windows::Win32::Graphics::Gdi::DT_VCENTER
                | windows::Win32::Graphics::Gdi::DT_SINGLELINE,
        );
        SelectObject(hdc, old);
        let _ = DeleteObject(close_font);
    }
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn state_mut(hwnd: HWND) -> Option<&'static mut CardState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CardState;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect,
    SelectObject, SetBkMode, SetTextColor, FW_BOLD, FW_NORMAL, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
    LoadCursorW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, IDC_ARROW, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, WM_ACTIVATE, WM_DESTROY,
    WM_KEYDOWN, WM_LBUTTONUP, WM_PAINT, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::flyout_place::FlyoutPlace;
use crate::menu_theme::MenuTheme;

const CLASS_NAME: PCWSTR = w!("StartLiteBatteryFlyout");

pub struct BatteryFlyout;

struct FlyoutState {
    percent: u8,
    status: String,
    detail: String,
    saver: String,
}

impl BatteryFlyout {
    pub fn hide() {
        unsafe {
            if let Ok(hwnd) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(CLASS_NAME, w!("Батарея"))
            {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    pub fn toggle() {
        unsafe {
            if let Ok(hwnd) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(CLASS_NAME, w!("Батарея"))
            {
                if IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    return;
                }
                refresh(hwnd);
                place(hwnd);
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(hwnd);
                return;
            }
            if let Some(hwnd) = create() {
                refresh(hwnd);
                place(hwnd);
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(hwnd);
            }
        }
    }
}

unsafe fn create() -> Option<HWND> {
    register_class().ok()?;
    let scale = scale();
    let width = px(360, scale);
    let height = px(220, scale);
    let (x, y) = FlyoutPlace::bottom_right(width, height);
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        CLASS_NAME,
        w!("Батарея"),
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
    .ok()?;
    let state = Box::new(FlyoutState {
        percent: 0,
        status: String::new(),
        detail: String::new(),
        saver: String::new(),
    });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
    Some(hwnd)
}

unsafe fn register_class() -> Result<(), String> {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(flyout_proc),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        let hwnd = windows::Win32::UI::WindowsAndMessaging::FindWindowW(CLASS_NAME, None).ok();
        if hwnd.is_none() {
            return Err("Не удалось создать окно батареи".into());
        }
    }
    Ok(())
}

unsafe extern "system" fn flyout_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            if y >= rect.bottom - px(52, scale()) {
                let _ = ShowWindow(hwnd, SW_HIDE);
                let _ = ShellExecuteW(
                    None,
                    w!("open"),
                    w!("ms-settings:batterysaver"),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u32 == VK_ESCAPE.0 as u32 {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if raw != 0 {
                drop(Box::from_raw(raw as *mut FlyoutState));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

unsafe fn refresh(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let mut power = SYSTEM_POWER_STATUS::default();
    if GetSystemPowerStatus(&mut power).is_err() {
        state.percent = 0;
        state.status = "Состояние батареи недоступно".into();
        state.detail = String::new();
        state.saver = String::new();
        return;
    }
    state.percent = if power.BatteryLifePercent == 255 {
        0
    } else {
        power.BatteryLifePercent
    };
    state.status = if power.ACLineStatus == 1 {
        "Питание от сети".into()
    } else {
        "Работа от батареи".into()
    };
    state.detail = remaining_text(power.BatteryLifeTime);
    state.saver = if power.SystemStatusFlag & 1 == 1 {
        "Энергосбережение включено".into()
    } else {
        "Энергосбережение выключено".into()
    };
    let _ = InvalidateRect(hwnd, None, false);
}

fn remaining_text(seconds: u32) -> String {
    if seconds == u32::MAX || seconds == 0 {
        return String::new();
    }
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    if hours > 0 {
        format!("Осталось примерно {hours} ч {minutes} мин")
    } else {
        format!("Осталось примерно {minutes} мин")
    }
}

unsafe fn place(hwnd: HWND) {
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_ok() {
        let width = (rect.right - rect.left).max(1);
        let height = (rect.bottom - rect.top).max(1);
        let (x, y) = FlyoutPlace::bottom_right(width, height);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
            x,
            y,
            width,
            height,
            windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW,
        );
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let Some(state) = state_mut(hwnd) else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };
    let theme = MenuTheme::system();
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    fill(hdc, &rect, theme.background);
    let border = RECT {
        left: 0,
        top: 0,
        right: rect.right,
        bottom: 1,
    };
    fill(hdc, &border, theme.border);
    let scale = scale();
    let title_font = CreateFontW(
        -px(18, scale),
        0,
        0,
        0,
        FW_BOLD.0 as i32,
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
    let font = CreateFontW(
        -px(15, scale),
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
    let old = SelectObject(hdc, title_font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(theme.text));
    draw_text(
        hdc,
        &format!("Батарея  {}%", state.percent),
        px(18, scale),
        px(16, scale),
        rect.right - px(18, scale),
        px(48, scale),
    );
    SelectObject(hdc, font);
    draw_text(
        hdc,
        &state.status,
        px(18, scale),
        px(56, scale),
        rect.right - px(18, scale),
        px(84, scale),
    );
    if !state.detail.is_empty() {
        draw_text(
            hdc,
            &state.detail,
            px(18, scale),
            px(86, scale),
            rect.right - px(18, scale),
            px(114, scale),
        );
    }
    draw_text(
        hdc,
        &state.saver,
        px(18, scale),
        px(118, scale),
        rect.right - px(18, scale),
        px(146, scale),
    );
    let link_top = rect.bottom - px(52, scale);
    let line = RECT {
        left: px(18, scale),
        top: link_top,
        right: rect.right - px(18, scale),
        bottom: link_top + 1,
    };
    fill(hdc, &line, theme.border);
    let _ = SetTextColor(hdc, COLORREF(theme.text));
    draw_text(
        hdc,
        "Параметры питания",
        px(18, scale),
        link_top + px(8, scale),
        rect.right - px(18, scale),
        rect.bottom - px(8, scale),
    );
    SelectObject(hdc, old);
    let _ = DeleteObject(title_font);
    let _ = DeleteObject(font);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn fill(hdc: windows::Win32::Graphics::Gdi::HDC, rect: &RECT, color: u32) {
    let brush = CreateSolidBrush(COLORREF(color));
    let _ = FillRect(hdc, rect, brush);
    let _ = DeleteObject(brush);
}

unsafe fn draw_text(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    text: &str,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT {
        left,
        top,
        right,
        bottom,
    };
    let _ = windows::Win32::Graphics::Gdi::DrawTextW(
        hdc,
        &mut wide,
        &mut rect,
        windows::Win32::Graphics::Gdi::DT_LEFT
            | windows::Win32::Graphics::Gdi::DT_VCENTER
            | windows::Win32::Graphics::Gdi::DT_SINGLELINE
            | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
    );
}

unsafe fn state_mut(hwnd: HWND) -> Option<&'static mut FlyoutState> {
    let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if raw == 0 {
        None
    } else {
        Some(&mut *(raw as *mut FlyoutState))
    }
}

fn scale() -> f32 {
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

fn px(value: i32, scale: f32) -> i32 {
    (value as f32 * scale).round() as i32
}

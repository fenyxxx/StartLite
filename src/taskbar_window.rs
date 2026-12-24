use std::path::PathBuf;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, EndPaint, FillRect, InvalidateRect, SelectObject, SetBkMode, SetTextColor,
    FW_NORMAL, HDC, HFONT, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_BOTTOM, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABN_POSCHANGED,
    APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetSystemMetrics, KillTimer,
    LoadCursorW, MoveWindow, PostMessageW, RegisterClassW, SetTimer, SetWindowLongPtrW, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, IDC_ARROW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_APP,
    WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use crate::menu_theme::MenuTheme;
use crate::running_apps::RunningApps;
use crate::shell_icon::{draw_icon, IconCache};
use crate::shell_taskbar::ShellTaskbar;
use crate::start_menu_window::{launch_path, WM_STARTLITE_START_CANCEL, WM_STARTLITE_START_DOWN};
use crate::taskbar_button::TaskbarButton;
use crate::taskbar_pins::TaskbarPins;
const CLASS_NAME: PCWSTR = w!("StartLiteTaskbarWindow");
const APPBAR_CALLBACK: u32 = WM_APP + 50;
pub const WM_STARTLITE_TASKBAR_MENU: u32 = WM_APP + 60;
pub const WM_STARTLITE_START_CLICK: u32 = WM_APP + 61;
const TIMER_CLOCK: usize = 1;
const TIMER_APPS: usize = 2;
const TIMER_SHELL: usize = 3;
const BASE_HEIGHT: i32 = 52;
const BASE_START: i32 = 52;
const BASE_BUTTON: i32 = 46;
const BASE_CLOCK: i32 = 118;

pub struct TaskbarWindow {
    hwnd: HWND,
}

struct TaskbarState {
    tray: HWND,
    font: HFONT,
    theme: MenuTheme,
    scale: f32,
    height: i32,
    buttons: Vec<TaskbarButton>,
    icons: IconCache,
    hover: Hover,
    clock: String,
    date: String,
    start_held: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hover {
    None,
    Start,
    Button(usize),
}

impl TaskbarWindow {
    pub fn create(tray: HWND) -> Result<Self, String> {
        register_class()?;
        let scale = dpi_scale();
        let height = px(BASE_HEIGHT, scale);
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                CLASS_NAME,
                w!("StartLiteTaskbar"),
                WS_POPUP | WS_VISIBLE,
                0,
                screen_height - height,
                width,
                height,
                None,
                None,
                None,
                None,
            )
            .map_err(|error| format!("Не удалось создать панель задач: {error}"))?
        };
        let state = Box::new(TaskbarState {
            tray,
            font: create_font(scale),
            theme: MenuTheme::system(),
            scale,
            height,
            buttons: Vec::new(),
            icons: IconCache::new(),
            hover: Hover::None,
            clock: String::new(),
            date: String::new(),
            start_held: false,
        });
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            refresh_buttons(hwnd);
            fit_beside_tray(hwnd);
            let _ = SetTimer(hwnd, TIMER_CLOCK, 1000, None);
            let _ = SetTimer(hwnd, TIMER_APPS, 1000, None);
            let _ = SetTimer(hwnd, TIMER_SHELL, 1500, None);
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        Ok(Self { hwnd })
    }
}

impl Drop for TaskbarWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = KillTimer(self.hwnd, TIMER_CLOCK);
                let _ = KillTimer(self.hwnd, TIMER_APPS);
                let _ = KillTimer(self.hwnd, TIMER_SHELL);
                let _ = DestroyWindow(self.hwnd);
            }
        }
        ShellTaskbar::show();
    }
}

fn dpi_scale() -> f32 {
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

fn register_class() -> Result<(), String> {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(taskbar_proc),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&class) };
    if atom == 0 {
        let error = unsafe { windows::Win32::Foundation::GetLastError() };
        if error.0 != 1410 {
            return Err(format!("RegisterClassW панели вернул код {}", error.0));
        }
    }
    Ok(())
}

fn create_font(scale: f32) -> HFONT {
    unsafe {
        CreateFontW(
            -px(14, scale),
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
        )
    }
}

unsafe extern "system" fn taskbar_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(state) = state_mut(hwnd) {
                let next = hit_test(state, x, y);
                if next != state.hover {
                    state.hover = next;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            begin_start_press(hwnd, x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if finish_start_press(hwnd, x, y) {
                LRESULT(0)
            } else {
                activate(hwnd, x, y);
                LRESULT(0)
            }
        }
        WM_RBUTTONUP => {
            if let Some(state) = state_mut(hwnd) {
                let _ = PostMessageW(state.tray, WM_STARTLITE_TASKBAR_MENU, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_CLOCK => {}
                TIMER_APPS => refresh_buttons(hwnd),
                TIMER_SHELL => fit_beside_tray(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        APPBAR_CALLBACK => {
            if wparam.0 as u32 == ABN_POSCHANGED {
                fit_beside_tray(hwnd);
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

unsafe fn fit_beside_tray(hwnd: HWND) {
    let Some(area) = ShellTaskbar::show_tray_only() else {
        return;
    };
    if let Some(state) = state_mut(hwnd) {
        state.height = area.height.max(1);
    }
    let _ = MoveWindow(hwnd, 0, area.top, area.left.max(1), area.height.max(1), true);
    let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
        0,
        area.top,
        area.left.max(1),
        area.height.max(1),
        windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
    );
    let _ = InvalidateRect(hwnd, None, false);
}

unsafe fn register_appbar(hwnd: HWND, create: bool) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let mut data = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: APPBAR_CALLBACK,
        ..Default::default()
    };
    if create {
        let _ = SHAppBarMessage(ABM_NEW, &mut data);
    }
    let width = GetSystemMetrics(SM_CXSCREEN);
    let height = GetSystemMetrics(SM_CYSCREEN);
    data.uEdge = ABE_BOTTOM;
    data.rc = RECT {
        left: 0,
        top: height - state.height,
        right: width,
        bottom: height,
    };
    let _ = SHAppBarMessage(ABM_QUERYPOS, &mut data);
    let screen_height = GetSystemMetrics(SM_CYSCREEN);
    data.rc.bottom = screen_height;
    data.rc.top = screen_height - state.height;
    data.rc.left = 0;
    data.rc.right = GetSystemMetrics(SM_CXSCREEN);
    let _ = SHAppBarMessage(ABM_SETPOS, &mut data);
    let _ = MoveWindow(hwnd, 0, screen_height - state.height, data.rc.right, state.height, true);
}

unsafe fn unregister_appbar(hwnd: HWND) {
    let mut data = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        ..Default::default()
    };
    let _ = SHAppBarMessage(ABM_REMOVE, &mut data);
}

unsafe fn refresh_clock(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let now = windows::Win32::System::SystemInformation::GetLocalTime();
    state.clock = format!("{:02}:{:02}", now.wHour, now.wMinute);
    state.date = format!("{:02}.{:02}.{:04}", now.wDay, now.wMonth, now.wYear);
    let _ = InvalidateRect(hwnd, None, false);
}

unsafe fn refresh_buttons(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let pins = TaskbarPins::load();
    let running = RunningApps::list();
    let previous = state.buttons.clone();
    let mut buttons = Vec::new();
    let mut used = vec![false; running.len()];
    for pin in pins {
        let previous_hwnd = previous.iter().find_map(|button| {
            if button.path == pin.path {
                button.hwnd
            } else {
                None
            }
        });
        let matched = previous_hwnd
            .and_then(|hwnd| {
                running.iter().enumerate().find(|(index, app)| {
                    !used[*index] && app.hwnd == hwnd && pin_matches(&pin, app)
                })
            })
            .or_else(|| {
                running
                    .iter()
                    .enumerate()
                    .find(|(index, app)| !used[*index] && pin_matches(&pin, app))
            });
        if let Some((index, app)) = matched {
            let window = app.hwnd;
            for (other, candidate) in running.iter().enumerate() {
                if pin_matches(&pin, candidate) {
                    used[other] = true;
                }
            }
            used[index] = true;
            buttons.push(TaskbarButton {
                title: pin.title,
                path: pin.path,
                hwnd: Some(window),
            });
        } else {
            buttons.push(TaskbarButton {
                title: pin.title,
                path: pin.path,
                hwnd: None,
            });
        }
    }
    let mut ordered = Vec::new();
    for button in &previous {
        let Some(hwnd) = button.hwnd else {
            continue;
        };
        if let Some((index, _)) = running.iter().enumerate().find(|(index, app)| {
            !used[*index] && app.hwnd == hwnd && !ordered.contains(index)
        }) {
            ordered.push(index);
        }
    }
    for index in 0..running.len() {
        if !used[index] && !ordered.contains(&index) {
            ordered.push(index);
        }
    }
    for index in ordered {
        used[index] = true;
        let app = &running[index];
        let path = if app.path.as_os_str().is_empty() {
            PathBuf::from(&app.title)
        } else {
            app.path.clone()
        };
        buttons.push(TaskbarButton {
            title: app.title.clone(),
            path,
            hwnd: Some(app.hwnd),
        });
    }
    state.buttons = buttons;
    let _ = InvalidateRect(hwnd, None, false);
}

fn pin_matches(pin: &crate::taskbar_pins::TaskbarPin, app: &crate::running_apps::RunningApp) -> bool {
    let Some(target) = pin.target.as_ref() else {
        return false;
    };
    if app.path.as_os_str().is_empty() {
        return false;
    }
    app.path
        .to_string_lossy()
        .eq_ignore_ascii_case(&target.to_string_lossy())
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let Some(state) = state_mut(hwnd) else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let memory = CreateCompatibleDC(hdc);
    let bitmap = CreateCompatibleBitmap(hdc, rect.right.max(1), rect.bottom.max(1));
    let old_bitmap = SelectObject(memory, bitmap);
    fill(memory, &rect, state.theme.background);
    paint_start(memory, state, &rect);
    paint_buttons(memory, state, &rect);
    let top = RECT {
        left: 0,
        top: 0,
        right: rect.right,
        bottom: 1,
    };
    fill(memory, &top, state.theme.border);
    let _ = BitBlt(
        hdc,
        0,
        0,
        rect.right,
        rect.bottom,
        memory,
        0,
        0,
        SRCCOPY,
    );
    SelectObject(memory, old_bitmap);
    let _ = DeleteObject(bitmap);
    let _ = DeleteDC(memory);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn paint_start(hdc: HDC, state: &TaskbarState, rect: &RECT) {
    let width = px(BASE_START, state.scale);
    let button = RECT {
        left: px(6, state.scale),
        top: px(6, state.scale),
        right: width - px(4, state.scale),
        bottom: rect.bottom - px(6, state.scale),
    };
    if state.hover == Hover::Start {
        fill(hdc, &button, state.theme.hover);
    }
    let size = px(10, state.scale);
    let gap = px(3, state.scale);
    let origin_x = button.left + (button.right - button.left - size * 2 - gap) / 2;
    let origin_y = button.top + (button.bottom - button.top - size * 2 - gap) / 2;
    let color = rgb_color(0, 120, 215);
    for row in 0..2 {
        for col in 0..2 {
            let cell = RECT {
                left: origin_x + col * (size + gap),
                top: origin_y + row * (size + gap),
                right: origin_x + col * (size + gap) + size,
                bottom: origin_y + row * (size + gap) + size,
            };
            fill(hdc, &cell, color);
        }
    }
}

unsafe fn paint_buttons(hdc: HDC, state: &mut TaskbarState, rect: &RECT) {
    let start = px(BASE_START, state.scale);
    let button_width = px(BASE_BUTTON, state.scale);
    let limit = rect.right - px(8, state.scale);
    for (index, button) in state.buttons.iter().enumerate() {
        let left = start + index as i32 * button_width;
        if left + button_width > limit {
            break;
        }
        let item = RECT {
            left: left + px(3, state.scale),
            top: px(6, state.scale),
            right: left + button_width - px(3, state.scale),
            bottom: rect.bottom - px(6, state.scale),
        };
        if state.hover == Hover::Button(index) || button.hwnd.is_some() {
            let color = if state.hover == Hover::Button(index) {
                state.theme.hover
            } else {
                state.theme.left
            };
            fill(hdc, &item, color);
        }
        let icon_size = px(24, state.scale);
        let icon = state.icons.large(&button.path);
        let icon_x = item.left + (item.right - item.left - icon_size) / 2;
        let icon_y = item.top + (item.bottom - item.top - icon_size) / 2;
        draw_icon(hdc, icon, icon_x, icon_y, icon_size);
    }
}

unsafe fn paint_clock(hdc: HDC, state: &TaskbarState, rect: &RECT) {
    let old_font = SelectObject(hdc, state.font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(state.theme.text));
    let clock_width = px(BASE_CLOCK, state.scale);
    draw_text(
        hdc,
        &state.clock,
        rect.right - clock_width,
        px(6, state.scale),
        rect.right - px(12, state.scale),
        rect.bottom / 2 + px(2, state.scale),
    );
    draw_text(
        hdc,
        &state.date,
        rect.right - clock_width,
        rect.bottom / 2 - px(2, state.scale),
        rect.right - px(12, state.scale),
        rect.bottom - px(6, state.scale),
    );
    SelectObject(hdc, old_font);
}

unsafe fn begin_start_press(hwnd: HWND, x: i32, y: i32) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    if hit_test(state, x, y) != Hover::Start {
        return;
    }
    state.start_held = true;
    let _ = SetCapture(hwnd);
    if let Ok(menu) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(
        w!("StartLiteMenuWindow"),
        w!("StartLite"),
    ) {
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            menu,
            WM_STARTLITE_START_DOWN,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

unsafe fn finish_start_press(hwnd: HWND, x: i32, y: i32) -> bool {
    let Some(state) = state_mut(hwnd) else {
        return false;
    };
    if !state.start_held {
        return false;
    }
    state.start_held = false;
    let _ = ReleaseCapture();
    let on_start = hit_test(state, x, y) == Hover::Start;
    if on_start {
        let _ = PostMessageW(state.tray, WM_STARTLITE_START_CLICK, WPARAM(0), LPARAM(0));
    } else if let Ok(menu) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(
        w!("StartLiteMenuWindow"),
        w!("StartLite"),
    ) {
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            menu,
            WM_STARTLITE_START_CANCEL,
            WPARAM(0),
            LPARAM(0),
        );
    }
    true
}

unsafe fn activate(hwnd: HWND, x: i32, y: i32) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    match hit_test(state, x, y) {
        Hover::Start => {
            let _ = PostMessageW(state.tray, WM_STARTLITE_START_CLICK, WPARAM(0), LPARAM(0));
        }
        Hover::Button(index) => {
            if let Some(button) = state.buttons.get(index) {
                if let Some(window) = button.hwnd {
                    RunningApps::activate(window);
                } else {
                    launch_path(&button.path);
                }
            }
        }
        Hover::None => {}
    }
}

fn hit_test(state: &TaskbarState, x: i32, y: i32) -> Hover {
    let _ = y;
    if x >= px(6, state.scale) && x <= px(BASE_START, state.scale) {
        return Hover::Start;
    }
    let start = px(BASE_START, state.scale);
    let button_width = px(BASE_BUTTON, state.scale);
    if x < start {
        return Hover::None;
    }
    let index = ((x - start) / button_width) as usize;
    if index < state.buttons.len() {
        Hover::Button(index)
    } else {
        Hover::None
    }
}

unsafe fn fill(hdc: HDC, rect: &RECT, color: u32) {
    let brush = CreateSolidBrush(COLORREF(color));
    let _ = FillRect(hdc, rect, brush);
    let _ = DeleteObject(brush);
}

unsafe fn draw_text(hdc: HDC, text: &str, left: i32, top: i32, right: i32, bottom: i32) {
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
        windows::Win32::Graphics::Gdi::DT_RIGHT
            | windows::Win32::Graphics::Gdi::DT_VCENTER
            | windows::Win32::Graphics::Gdi::DT_SINGLELINE,
    );
}

fn rgb_color(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

unsafe fn state_mut(hwnd: HWND) -> Option<&'static mut TaskbarState> {
    let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
        as *mut TaskbarState;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe fn free_state(hwnd: HWND) {
    let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
        as *mut TaskbarState;
    if ptr.is_null() {
        return;
    }
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    let state = Box::from_raw(ptr);
    let _ = DeleteObject(state.font);
}

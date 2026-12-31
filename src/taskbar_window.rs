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
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetCursorPos, GetSystemMetrics, GetWindowRect, KillTimer, LoadCursorW, MoveWindow, PostMessageW,
    RegisterClassW, SetTimer, SetWindowLongPtrW, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, IDC_ARROW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_APP,
    WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use crate::button_window::ButtonWindow;
use crate::menu_theme::MenuTheme;
use crate::running_apps::RunningApps;
use crate::shell_icon::{draw_icon, IconCache};
use crate::shell_taskbar::ShellTaskbar;
use crate::start_menu_window::{launch_path, WM_STARTLITE_START_CANCEL, WM_STARTLITE_START_DOWN};
use crate::taskbar_button::TaskbarButton;
use crate::taskbar_button_menu::{ButtonCommand, TaskbarButtonMenu};
use crate::taskbar_pins::TaskbarPins;
use crate::taskbar_tip::TaskbarTip;
use crate::preview_card::{
    WM_STARTLITE_PREVIEW_CLOSE, WM_STARTLITE_PREVIEW_FOCUS, WM_STARTLITE_PREVIEW_LEAVE,
};
use crate::window_picker::WindowPicker;
use crate::tray_color::TrayColor;
use crate::tray_icons::TrayIcons;
use crate::tray_layout::TrayLayout;
use crate::window_preview::WindowPreview;
const CLASS_NAME: PCWSTR = w!("StartLiteTaskbarWindow");
const APPBAR_CALLBACK: u32 = WM_APP + 50;
pub const WM_STARTLITE_TASKBAR_MENU: u32 = WM_APP + 60;
pub const WM_STARTLITE_START_CLICK: u32 = WM_APP + 61;
const TIMER_CLOCK: usize = 1;
const TIMER_APPS: usize = 2;
const TIMER_SHELL: usize = 3;
const TIMER_PREVIEW_SHOW: usize = 4;
const TIMER_PREVIEW_HIDE: usize = 5;
const BASE_HEIGHT: i32 = 52;
const BASE_START: i32 = 52;
const BASE_BUTTON: i32 = 46;
const BASE_CLOCK: i32 = 118;

pub struct TaskbarWindow {
    hwnd: HWND,
    tip: TaskbarTip,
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
    tip: HWND,
    tray_color: TrayColor,
    color_retries: u8,
    preview: WindowPreview,
    preview_button: Option<usize>,
    tray_width: i32,
    separator_x: i32,
    splitter_drag: bool,
    screen_width: i32,
    tray_icons: TrayIcons,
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
        let tip = TaskbarTip::create()?;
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
            tip: tip.hwnd(),
            tray_color: TrayColor::new(MenuTheme::system().background),
            color_retries: 40,
            preview: WindowPreview::new(),
            preview_button: None,
            tray_width: TrayLayout::load().unwrap_or(0),
            separator_x: 0,
            splitter_drag: false,
            screen_width: width,
            tray_icons: TrayIcons::begin(px(32, scale)),
        });
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            refresh_buttons(hwnd);
            fit_beside_tray(hwnd);
            refresh_bar_color(hwnd);
            let _ = SetTimer(hwnd, TIMER_CLOCK, 1000, None);
            let _ = SetTimer(hwnd, TIMER_APPS, 1000, None);
            let _ = SetTimer(hwnd, TIMER_SHELL, 250, None);
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        Ok(Self { hwnd, tip })
    }
}

impl Drop for TaskbarWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = KillTimer(self.hwnd, TIMER_CLOCK);
                let _ = KillTimer(self.hwnd, TIMER_APPS);
            let _ = KillTimer(self.hwnd, TIMER_SHELL);
            let _ = KillTimer(self.hwnd, TIMER_PREVIEW_SHOW);
            let _ = KillTimer(self.hwnd, TIMER_PREVIEW_HIDE);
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
        0x0015 | 0x001A | 0x007E | 0x0218 | 0x031A | 0x0320 => {
            refresh_bar_color(hwnd);
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(state) = state_mut(hwnd) {
                if state.splitter_drag {
                    resize_tray(hwnd, x);
                } else {
                    let next = hit_test(state, x, y);
                    if next != state.hover {
                        state.hover = next;
                        update_tip(hwnd, state);
                        schedule_preview(hwnd, state);
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
            }
            let mut track = windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>() as u32,
                dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&mut track);
            LRESULT(0)
        }
        0x02A3 => {
            if let Some(state) = state_mut(hwnd) {
                state.hover = Hover::None;
                TaskbarTip::hide_hwnd(state.tip);
                let _ = KillTimer(hwnd, TIMER_PREVIEW_SHOW);
                let _ = SetTimer(hwnd, TIMER_PREVIEW_HIDE, 280, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if splitter_hit(hwnd, x) {
                if let Some(state) = state_mut(hwnd) {
                    state.splitter_drag = true;
                }
                let _ = SetCapture(hwnd);
            } else {
                begin_start_press(hwnd, x, y);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if finish_splitter_drag(hwnd) {
                LRESULT(0)
            } else if finish_start_press(hwnd, x, y) {
                LRESULT(0)
            } else {
                activate(hwnd, x, y);
                LRESULT(0)
            }
        }
        0x0020 => {
            let x = cursor_client_x(hwnd);
            if splitter_hit(hwnd, x) || splitter_dragging(hwnd) {
                if let Ok(cursor) = windows::Win32::UI::WindowsAndMessaging::LoadCursorW(
                    None,
                    windows::Win32::UI::WindowsAndMessaging::IDC_SIZEWE,
                ) {
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetCursor(cursor);
                }
                LRESULT(1)
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_RBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            handle_right_click(hwnd, x, y);
            LRESULT(0)
        }
        WM_STARTLITE_PREVIEW_FOCUS => {
            hide_preview(hwnd);
            LRESULT(0)
        }
        WM_STARTLITE_PREVIEW_CLOSE => {
            refresh_buttons(hwnd);
            hide_preview(hwnd);
            LRESULT(0)
        }
        WM_STARTLITE_PREVIEW_LEAVE => {
            let _ = SetTimer(hwnd, TIMER_PREVIEW_HIDE, 280, None);
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_CLOCK => {}
                TIMER_APPS => refresh_buttons(hwnd),
                TIMER_SHELL => {
                    fit_beside_tray(hwnd);
                    retry_bar_color(hwnd);
                }
                TIMER_PREVIEW_SHOW => show_preview(hwnd),
                TIMER_PREVIEW_HIDE => hide_preview_if_away(hwnd),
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

unsafe fn refresh_bar_color(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    if TrayColor::screen_covered() {
        return;
    }
    if state.tray_color.adopt(TrayColor::sample()) {
        let _ = InvalidateRect(hwnd, None, false);
    }
}

unsafe fn retry_bar_color(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    if state.tray_color.current_usable() && state.color_retries == 0 {
        return;
    }
    if state.color_retries > 0 {
        state.color_retries -= 1;
    }
    refresh_bar_color(hwnd);
}

unsafe fn fit_beside_tray(hwnd: HWND) {
    let Some(metrics) = ShellTaskbar::tray_metrics() else {
        return;
    };
    let screen = GetSystemMetrics(SM_CXSCREEN).max(1);
    let natural = (screen - metrics.left).max(1);
    let user_width = if let Some(state) = state_mut(hwnd) {
        if state.tray_icons.base_width() == 0 {
            state.tray_icons.set_base_width(natural);
        }
        let desired = TrayLayout::desired_width(state.tray_width, natural);
        state.tray_width = desired;
        let count = state.tray_icons.fit_count(desired);
        state.tray_icons.apply(count);
        desired
    } else {
        natural
    };
    let Some(metrics) = ShellTaskbar::tray_metrics() else {
        return;
    };
    let place = TrayLayout::place(screen, metrics.left, user_width);
    let Some(area) = ShellTaskbar::reveal_tray() else {
        return;
    };
    let bar_width = place.bar_width.max(1);
    let bar_height = area.height.max(1);
    if let Some(state) = state_mut(hwnd) {
        state.height = area.height.max(1);
        state.screen_width = screen;
        state.tray_width = place.tray_width;
        state.separator_x = place.separator_x.min(place.bar_width);
    }
    let mut current = RECT::default();
    let _ = GetWindowRect(hwnd, &mut current);
    let moved = current.left != 0
        || current.top != area.top
        || current.right - current.left != bar_width
        || current.bottom - current.top != bar_height;
    if moved {
        let _ = MoveWindow(hwnd, 0, area.top, bar_width, bar_height, true);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
            0,
            area.top,
            bar_width,
            bar_height,
            windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
        );
    } else {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
            0,
            0,
            0,
            0,
            windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOREDRAW,
        );
    }
    if moved {
        let _ = windows::Win32::Graphics::Gdi::RedrawWindow(
            hwnd,
            None,
            None,
            windows::Win32::Graphics::Gdi::RDW_INVALIDATE
                | windows::Win32::Graphics::Gdi::RDW_ERASE
                | windows::Win32::Graphics::Gdi::RDW_UPDATENOW,
        );
    }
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
            let windows = matching_windows(&pin, &running);
            buttons.push(TaskbarButton {
                title: pin.title,
                path: pin.path.clone(),
                target: pin.target.clone().unwrap_or(pin.path),
                hwnd: Some(window),
                pinned: true,
                windows,
            });
        } else {
            buttons.push(TaskbarButton {
                title: pin.title,
                path: pin.path.clone(),
                target: pin.target.unwrap_or(pin.path),
                hwnd: None,
                pinned: true,
                windows: Vec::new(),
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
            target: path.clone(),
            path,
            hwnd: Some(app.hwnd),
            pinned: false,
            windows: vec![ButtonWindow {
                hwnd: app.hwnd,
                title: app.title.clone(),
            }],
        });
    }
    state.buttons = buttons;
    if state.preview.is_visible() {
        let still_grouped = state
            .preview_button
            .and_then(|index| state.buttons.get(index))
            .map(|button| button.windows.len() > 1)
            .unwrap_or(false);
        if !still_grouped {
            state.preview.hide();
            state.preview_button = None;
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
}

fn matching_windows(
    pin: &crate::taskbar_pins::TaskbarPin,
    running: &[crate::running_apps::RunningApp],
) -> Vec<ButtonWindow> {
    running
        .iter()
        .filter(|app| pin_matches(pin, app))
        .map(|app| ButtonWindow {
            hwnd: app.hwnd,
            title: app.title.clone(),
        })
        .collect()
}

unsafe fn update_tip(hwnd: HWND, state: &TaskbarState) {
    match state.hover {
        Hover::Start => TaskbarTip::show_hwnd(state.tip, "Пуск", px(8, state.scale), tip_y(hwnd), state.scale),
        Hover::Button(index) => {
            if let Some(button) = state.buttons.get(index) {
                if button.windows.len() > 1 {
                    TaskbarTip::hide_hwnd(state.tip);
                    return;
                }
                let left = px(BASE_START, state.scale) + index as i32 * px(BASE_BUTTON, state.scale);
                let mut rect = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect);
                TaskbarTip::show_hwnd(
                    state.tip,
                    &button.title,
                    rect.left + left,
                    rect.top,
                    state.scale,
                );
            }
        }
        Hover::None => TaskbarTip::hide_hwnd(state.tip),
    }
}

unsafe fn schedule_preview(hwnd: HWND, state: &mut TaskbarState) {
    let _ = KillTimer(hwnd, TIMER_PREVIEW_SHOW);
    let _ = KillTimer(hwnd, TIMER_PREVIEW_HIDE);
    let multi = match state.hover {
        Hover::Button(index) => state
            .buttons
            .get(index)
            .map(|button| button.windows.len() > 1)
            .unwrap_or(false),
        _ => false,
    };
    if multi {
        if state.preview_button != match state.hover {
            Hover::Button(index) => Some(index),
            _ => None,
        } {
            state.preview.hide();
        }
        let _ = SetTimer(hwnd, TIMER_PREVIEW_SHOW, 350, None);
    } else if state.preview.is_visible() {
        let _ = SetTimer(hwnd, TIMER_PREVIEW_HIDE, 280, None);
    }
}

unsafe fn show_preview(hwnd: HWND) {
    let _ = KillTimer(hwnd, TIMER_PREVIEW_SHOW);
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let Hover::Button(index) = state.hover else {
        return;
    };
    let Some(button) = state.buttons.get(index) else {
        return;
    };
    if button.windows.len() < 2 {
        return;
    }
    let left = px(BASE_START, state.scale) + index as i32 * px(BASE_BUTTON, state.scale);
    let button_width = px(BASE_BUTTON, state.scale);
    let mut rect = RECT::default();
    let _ = GetWindowRect(hwnd, &mut rect);
    let windows = button.windows.clone();
    let scale = state.scale;
    state.preview.show(
        hwnd,
        rect.left + left + button_width / 2,
        rect.top,
        &windows,
        scale,
    );
    state.preview_button = Some(index);
}

unsafe fn hide_preview_if_away(hwnd: HWND) {
    let _ = KillTimer(hwnd, TIMER_PREVIEW_HIDE);
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    if state.preview.contains_cursor() || cursor_on_preview_button(hwnd, state) {
        return;
    }
    state.preview.hide();
    state.preview_button = None;
}

unsafe fn hide_preview(hwnd: HWND) {
    let _ = KillTimer(hwnd, TIMER_PREVIEW_SHOW);
    let _ = KillTimer(hwnd, TIMER_PREVIEW_HIDE);
    if let Some(state) = state_mut(hwnd) {
        state.preview.hide();
        state.preview_button = None;
    }
}

unsafe fn cursor_on_preview_button(hwnd: HWND, state: &TaskbarState) -> bool {
    let Some(index) = state.preview_button else {
        return false;
    };
    let mut point = windows::Win32::Foundation::POINT::default();
    let _ = GetCursorPos(&mut point);
    let mut rect = RECT::default();
    let _ = GetWindowRect(hwnd, &mut rect);
    if point.y < rect.top || point.y > rect.bottom {
        return false;
    }
    hit_test(state, point.x - rect.left, point.y - rect.top) == Hover::Button(index)
}

fn tip_y(hwnd: HWND) -> i32 {
    let mut rect = RECT::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect);
    }
    rect.top
}

unsafe fn handle_right_click(hwnd: HWND, x: i32, y: i32) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    TaskbarTip::hide_hwnd(state.tip);
    hide_preview(hwnd);
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    match hit_test(state, x, y) {
        Hover::Button(index) => {
            let Some(button) = state.buttons.get(index).cloned() else {
                return;
            };
            let owner = state.tray;
            match TaskbarButtonMenu::show(owner, &button) {
                ButtonCommand::Close => {
                    for window in &button.windows {
                        RunningApps::close(window.hwnd);
                    }
                }
                ButtonCommand::Pin => {
                    let _ = TaskbarPins::pin(&button.title, &button.target);
                    refresh_buttons(hwnd);
                }
                ButtonCommand::Unpin => {
                    let _ = TaskbarPins::unpin(&button.target);
                    refresh_buttons(hwnd);
                }
                ButtonCommand::None => {}
            }
        }
        _ => {
            let _ = PostMessageW(state.tray, WM_STARTLITE_TASKBAR_MENU, WPARAM(0), LPARAM(0));
        }
    }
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
    fill(memory, &rect, state.tray_color.current());
    paint_start(memory, state, &rect);
    paint_buttons(memory, state, &rect);
    paint_splitter(memory, state, &rect);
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
    let limit = button_limit(state, rect);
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
                if button.windows.len() > 1 {
                    let left = px(BASE_START, state.scale) + index as i32 * px(BASE_BUTTON, state.scale);
                    let mut rect = RECT::default();
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect);
                    WindowPicker::show(rect.left + left, rect.top, button.windows.clone());
                } else if let Some(window) = button.hwnd {
                    RunningApps::activate(window);
                } else {
                    launch_path(&button.path);
                }
            }
        }
        Hover::None => {}
    }
}

fn button_limit(state: &TaskbarState, rect: &RECT) -> i32 {
    let separator = if state.separator_x > 0 {
        state.separator_x
    } else {
        rect.right
    };
    (separator - px(10, state.scale)).min(rect.right - px(8, state.scale))
}

fn hit_test(state: &TaskbarState, x: i32, y: i32) -> Hover {
    let _ = y;
    if state.separator_x > 0 && x >= state.separator_x - px(8, state.scale) {
        return Hover::None;
    }
    if x >= px(6, state.scale) && x <= px(BASE_START, state.scale) {
        return Hover::Start;
    }
    let start = px(BASE_START, state.scale);
    let button_width = px(BASE_BUTTON, state.scale);
    if x < start {
        return Hover::None;
    }
    let index = ((x - start) / button_width) as usize;
    let left = start + index as i32 * button_width;
    if index < state.buttons.len() && left + button_width <= state.separator_x.max(left + button_width) {
        if state.separator_x > 0 && left + button_width > state.separator_x - px(10, state.scale) {
            Hover::None
        } else {
            Hover::Button(index)
        }
    } else {
        Hover::None
    }
}

unsafe fn paint_splitter(hdc: HDC, state: &TaskbarState, rect: &RECT) {
    if state.separator_x <= 0 {
        return;
    }
    let x = (state.separator_x - px(8, state.scale)).clamp(0, rect.right - 1);
    let line = RECT {
        left: x,
        top: px(16, state.scale),
        right: x + 1,
        bottom: rect.bottom - px(16, state.scale),
    };
    fill(hdc, &line, state.theme.border);
}

unsafe fn splitter_hit(hwnd: HWND, x: i32) -> bool {
    let Some(state) = state_mut(hwnd) else {
        return false;
    };
    if state.separator_x <= 0 {
        return false;
    }
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let grip = px(12, state.scale);
    x >= state.separator_x - grip && x <= state.separator_x + grip && x < rect.right
}

unsafe fn splitter_dragging(hwnd: HWND) -> bool {
    state_mut(hwnd)
        .map(|state| state.splitter_drag)
        .unwrap_or(false)
}

unsafe fn cursor_client_x(hwnd: HWND) -> i32 {
    let mut point = windows::Win32::Foundation::POINT::default();
    let _ = GetCursorPos(&mut point);
    let mut rect = RECT::default();
    let _ = GetWindowRect(hwnd, &mut rect);
    point.x - rect.left
}

unsafe fn resize_tray(hwnd: HWND, _x: i32) {
    let mut point = windows::Win32::Foundation::POINT::default();
    let _ = GetCursorPos(&mut point);
    if let Some(state) = state_mut(hwnd) {
        state.tray_width = (state.screen_width - point.x).max(1);
    }
    fit_beside_tray(hwnd);
}

unsafe fn finish_splitter_drag(hwnd: HWND) -> bool {
    let Some(state) = state_mut(hwnd) else {
        return false;
    };
    if !state.splitter_drag {
        return false;
    }
    state.splitter_drag = false;
    let width = state.tray_width;
    let _ = ReleaseCapture();
    TrayLayout::save(width);
    fit_beside_tray(hwnd);
    true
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

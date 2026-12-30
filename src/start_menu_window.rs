use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, EndPaint, FillRect, InvalidateRect, SelectObject, SetBkMode, SetTextColor,
    UpdateWindow, FW_BOLD, FW_NORMAL, HDC, HFONT, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_UP,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetSystemMetrics,
    GetLayeredWindowAttributes, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
    KillTimer, LoadCursorW, MoveWindow, RegisterClassW, SetForegroundWindow, SetLayeredWindowAttributes,
    SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW,
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, EN_CHANGE, GWLP_USERDATA, GWLP_WNDPROC, HMENU, HWND_TOPMOST,
    IDC_ARROW, LWA_ALPHA, SM_CYSCREEN, SPI_GETCLIENTAREAANIMATION, SPI_GETWORKAREA, SWP_NOACTIVATE,
    SW_HIDE, SW_SHOW, SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINDOW_EX_STYLE, WM_ACTIVATE,
    WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
};

use crate::file_search::FileSearch;
use crate::menu_animation::MenuAnimation;
use crate::menu_theme::MenuTheme;
use crate::power_action::PowerAction;
use crate::power_menu::{PowerCommand, PowerMenu};
use crate::shell_icon::{draw_icon, IconCache};
use crate::start_menu_item_menu::{ItemCommand, StartMenuItemMenu};
use crate::start_menu_model::{MenuPlace, MenuProgram, StartMenuModel};
use crate::taskbar_pins::TaskbarPins;

const CLASS_NAME: PCWSTR = w!("StartLiteMenuWindow");
const SEARCH_ID: i32 = 1001;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_STARTLITE_CHECK_FOCUS: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 40;
const TIMER_ANIM: usize = 4;
pub const WM_STARTLITE_START_DOWN: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 41;
pub const WM_STARTLITE_START_CANCEL: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 42;

const BASE_WIDTH: i32 = 640;
const BASE_HEIGHT: i32 = 680;
const BASE_HEADER: i32 = 56;
const BASE_FOOTER: i32 = 52;
const BASE_LEFT: i32 = 340;
const BASE_ITEM: i32 = 44;
const BASE_PLACE: i32 = 40;
const BASE_SEARCH: i32 = 32;
const BASE_ICON: i32 = 32;
const BASE_SMALL_ICON: i32 = 22;

pub struct StartMenuWindow {
    hwnd: HWND,
}

struct Layout {
    scale: f32,
    width: i32,
    height: i32,
    header: i32,
    footer: i32,
    left: i32,
    item: i32,
    place: i32,
    search: i32,
    icon: i32,
    small_icon: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuMode {
    Home,
    AllPrograms,
}

struct MenuState {
    search: HWND,
    font: HFONT,
    font_bold: HFONT,
    font_title: HFONT,
    model: StartMenuModel,
    theme: MenuTheme,
    layout: Layout,
    icons: IconCache,
    left_items: Vec<MenuProgram>,
    program_items: Vec<MenuProgram>,
    files: FileSearch,
    hover: Hit,
    mode: MenuMode,
    scroll: i32,
    old_search_proc: isize,
    start_press_active: bool,
    suppress_start_open: bool,
    popup_open: bool,
    animation: MenuAnimation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    None,
    Left(usize),
    Program(usize),
    AllPrograms,
    Back,
    Place(usize),
    LogOff,
    ShutDown,
}

impl StartMenuWindow {
    pub fn create() -> Result<Self, String> {
        register_class()?;
        let layout = Layout::measure();
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
                CLASS_NAME,
                w!("StartLite"),
                WS_POPUP | WS_CLIPCHILDREN,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                layout.width,
                layout.height,
                None,
                None,
                None,
                None,
            )
            .map_err(|error| format!("Не удалось создать окно меню: {error}"))?
        };
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        }
        Ok(Self { hwnd })
    }

    pub fn is_visible(&self) -> bool {
        unsafe {
            if !windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(self.hwnd).as_bool() {
                return false;
            }
            state_mut(self.hwnd)
                .map(|state| !state.animation.is_closing())
                .unwrap_or(true)
        }
    }

    pub fn toggle(&self) {
        self.clear_start_press();
        if self.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    pub fn toggle_from_start_button(&self) {
        if self.is_visible() {
            self.clear_start_press();
            self.hide();
            return;
        }
        if self.take_suppressed_start_open() {
            return;
        }
        self.clear_start_press();
        self.show();
    }

    fn clear_start_press(&self) {
        unsafe {
            if let Some(state) = state_mut(self.hwnd) {
                state.start_press_active = false;
                state.suppress_start_open = false;
            }
        }
    }

    fn take_suppressed_start_open(&self) -> bool {
        unsafe {
            let Some(state) = state_mut(self.hwnd) else {
                return false;
            };
            let suppressed = state.suppress_start_open;
            state.start_press_active = false;
            state.suppress_start_open = false;
            suppressed
        }
    }

    pub fn show(&self) {
        unsafe {
            if let Some(state) = state_mut(self.hwnd) {
                state.model = StartMenuModel::load();
                state.theme = MenuTheme::system();
                state.layout = Layout::measure();
                state.left_items = state.model.left_programs.clone();
                state.program_items.clear();
                state.files = FileSearch::load();
                state.icons.clear();
                state.hover = Hit::None;
                state.popup_open = false;
                state.mode = MenuMode::Home;
                state.scroll = 0;
                recreate_fonts(state);
                let _ = SetWindowTextW(state.search, w!(""));
                layout_search(self.hwnd);
            }
            begin_open_animation(self.hwnd);
            let _ = UpdateWindow(self.hwnd);
            force_foreground(self.hwnd);
            if let Some(state) = state_mut(self.hwnd) {
                let cue = to_wide("Найти программы и файлы");
                windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    state.search,
                    0x1501,
                    WPARAM(1),
                    LPARAM(cue.as_ptr() as isize),
                );
                windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    state.search,
                    windows::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                    WPARAM(state.font.0 as usize),
                    LPARAM(1),
                );
                let _ = SetFocus(state.search);
            }
            let _ = InvalidateRect(self.hwnd, None, true);
        }
    }

    pub fn hide(&self) {
        unsafe {
            begin_close_animation(self.hwnd);
        }
    }
}

impl Layout {
    fn measure() -> Self {
        let dpi = unsafe { GetDpiForSystem() };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let mut layout = Self {
            scale,
            width: px(BASE_WIDTH, scale),
            height: px(BASE_HEIGHT, scale),
            header: px(BASE_HEADER, scale),
            footer: px(BASE_FOOTER, scale),
            left: px(BASE_LEFT, scale),
            item: px(BASE_ITEM, scale),
            place: px(BASE_PLACE, scale),
            search: px(BASE_SEARCH, scale),
            icon: px(BASE_ICON, scale),
            small_icon: px(BASE_SMALL_ICON, scale),
        };
        unsafe {
            let mut work = RECT::default();
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut work as *mut RECT as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
            let max_height = (work.bottom - work.top - px(12, scale)).max(px(420, scale));
            if layout.height > max_height {
                layout.height = max_height;
            }
        }
        layout
    }
}

impl Drop for StartMenuWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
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
        lpfnWndProc: Some(menu_proc),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&class) };
    if atom == 0 {
        let error = unsafe { windows::Win32::Foundation::GetLastError() };
        if error.0 != 1410 {
            return Err(format!("RegisterClassW меню вернул код {}", error.0));
        }
    }
    Ok(())
}

unsafe extern "system" fn menu_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            if create_controls(hwnd).is_err() {
                return LRESULT(-1);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            if let Some(state) = state_mut(hwnd) {
                let hdc = HDC(wparam.0 as *mut _);
                let _ = SetBkMode(hdc, TRANSPARENT);
                let _ = SetTextColor(hdc, COLORREF(state.theme.text));
                let brush = CreateSolidBrush(COLORREF(state.theme.search_bg));
                return LRESULT(brush.0 as isize);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let notify = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == SEARCH_ID && notify == EN_CHANGE {
                apply_search(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(state) = state_mut(hwnd) {
                let next = hit_test(hwnd, state, x, y);
                if next != state.hover {
                    let previous = state.hover;
                    state.hover = next;
                    invalidate_hit(hwnd, state, previous);
                    invalidate_hit(hwnd, state, next);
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
                let previous = state.hover;
                state.hover = Hit::None;
                invalidate_hit(hwnd, state, previous);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            if let Some(state) = state_mut(hwnd) {
                if state.mode == MenuMode::AllPrograms {
                    state.scroll = (state.scroll - (delta as i32 / 120) * state.layout.item).max(0);
                    clamp_scroll(state);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            activate_hit(hwnd, x, y);
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_RBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            pin_from_menu(hwnd, x, y);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            handle_menu_key(hwnd, wparam.0 as u32);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let active = (wparam.0 & 0xFFFF) as u32;
            if active == 0 {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd,
                    WM_STARTLITE_CHECK_FOCUS,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            LRESULT(0)
        }
        WM_STARTLITE_START_DOWN => {
            if let Some(state) = state_mut(hwnd) {
                state.start_press_active = true;
            }
            LRESULT(0)
        }
        WM_STARTLITE_START_CANCEL => {
            if let Some(state) = state_mut(hwnd) {
                state.start_press_active = false;
                state.suppress_start_open = false;
            }
            LRESULT(0)
        }
        WM_STARTLITE_CHECK_FOCUS => {
            if !windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool()
                || state_mut(hwnd)
                    .map(|state| state.animation.is_closing())
                    .unwrap_or(false)
            {
                LRESULT(0)
            } else {
                let foreground = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
                if foreground != hwnd {
                    if let Some(state) = state_mut(hwnd) {
                        if state.popup_open {
                            return LRESULT(0);
                        }
                        if state.start_press_active {
                            state.suppress_start_open = true;
                        }
                    }
                    begin_close_animation(hwnd);
                }
                LRESULT(0)
            }
        }
        WM_TIMER => {
            if wparam.0 == TIMER_ANIM {
                step_animation(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            stop_animation(hwnd);
            free_state(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

unsafe fn create_controls(hwnd: HWND) -> Result<(), String> {
    let layout = Layout::measure();
    let theme = MenuTheme::system();
    let (font, font_bold, font_title) = create_fonts(&layout);
    let search = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("EDIT"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WS_BORDER,
        12,
        layout.height - layout.footer - layout.search - 12,
        layout.left - 24,
        layout.search,
        hwnd,
        HMENU(SEARCH_ID as *mut _),
        None,
        None,
    )
    .map_err(|error| format!("Не удалось создать поле поиска: {error}"))?;

    let old_search_proc = SetWindowLongPtrW(search, GWLP_WNDPROC, search_proc as *const () as isize);
    let model = StartMenuModel::load();
    let left_items = model.left_programs.clone();
    let state = Box::new(MenuState {
        search,
        font,
        font_bold,
        font_title,
        model,
        theme,
        layout,
        icons: IconCache::new(),
        left_items,
        program_items: Vec::new(),
        files: FileSearch::load(),
        hover: Hit::None,
        mode: MenuMode::Home,
        scroll: 0,
        old_search_proc,
        start_press_active: false,
        suppress_start_open: false,
        popup_open: false,
        animation: MenuAnimation::idle(),
    });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
    layout_search(hwnd);
    Ok(())
}

fn create_fonts(layout: &Layout) -> (HFONT, HFONT, HFONT) {
    unsafe {
        let font = CreateFontW(
            -px(15, layout.scale),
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
        let font_bold = CreateFontW(
            -px(15, layout.scale),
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
        let font_title = CreateFontW(
            -px(20, layout.scale),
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
        (font, font_bold, font_title)
    }
}

unsafe fn recreate_fonts(state: &mut MenuState) {
    let _ = DeleteObject(state.font);
    let _ = DeleteObject(state.font_bold);
    let _ = DeleteObject(state.font_title);
    let (font, font_bold, font_title) = create_fonts(&state.layout);
    state.font = font;
    state.font_bold = font_bold;
    state.font_title = font_title;
}

unsafe fn layout_search(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let _ = MoveWindow(
        state.search,
        px(14, state.layout.scale),
        state.layout.height - state.layout.footer - state.layout.search - px(12, state.layout.scale),
        state.layout.left - px(28, state.layout.scale),
        state.layout.search,
        true,
    );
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
    paint_header(memory, state, &rect);
    paint_left(memory, state, &rect);
    paint_right(memory, state, &rect);
    paint_footer(memory, state, &rect);
    paint_border(memory, state, &rect);
    let paint_width = (ps.rcPaint.right - ps.rcPaint.left).max(0);
    let paint_height = (ps.rcPaint.bottom - ps.rcPaint.top).max(0);
    let _ = BitBlt(
        hdc,
        ps.rcPaint.left,
        ps.rcPaint.top,
        paint_width,
        paint_height,
        memory,
        ps.rcPaint.left,
        ps.rcPaint.top,
        SRCCOPY,
    );
    SelectObject(memory, old_bitmap);
    let _ = DeleteObject(bitmap);
    let _ = DeleteDC(memory);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn paint_header(hdc: HDC, state: &MenuState, rect: &RECT) {
    let header = RECT {
        left: 0,
        top: 0,
        right: rect.right,
        bottom: state.layout.header,
    };
    fill(hdc, &header, state.theme.header);
    let old_font = SelectObject(hdc, state.font_title);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(state.theme.text));
    draw_text(
        hdc,
        &state.model.user_name,
        px(18, state.layout.scale),
        px(10, state.layout.scale),
        rect.right - px(16, state.layout.scale),
        state.layout.header - px(8, state.layout.scale),
    );
    SelectObject(hdc, old_font);
}

unsafe fn paint_left(hdc: HDC, state: &mut MenuState, rect: &RECT) {
    let left = RECT {
        left: 1,
        top: state.layout.header,
        right: state.layout.left,
        bottom: rect.bottom - state.layout.footer,
    };
    fill(hdc, &left, state.theme.left);

    let old_font = SelectObject(hdc, state.font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let list_top = list_top(state);
    let visible = visible_count(state);
    for offset in 0..visible {
        let index = offset;
        let Some(item) = state.left_items.get(index) else {
            break;
        };
        let top = list_top + offset as i32 * state.layout.item;
        let item_rect = RECT {
            left: px(8, state.layout.scale),
            top,
            right: state.layout.left - px(8, state.layout.scale),
            bottom: top + state.layout.item - px(2, state.layout.scale),
        };
        let selected = state.hover == Hit::Left(index);
        if selected {
            fill(hdc, &item_rect, state.theme.hover);
        }
        let icon = state.icons.large(&item.path);
        let icon_y = top + (state.layout.item - state.layout.icon) / 2;
        draw_icon(hdc, icon, px(16, state.layout.scale), icon_y, state.layout.icon);
        let _ = SetTextColor(
            hdc,
            COLORREF(if selected {
                state.theme.hover_text
            } else {
                state.theme.text
            }),
        );
        draw_text(
            hdc,
            &item.title,
            px(16, state.layout.scale) + state.layout.icon + px(10, state.layout.scale),
            top,
            state.layout.left - px(14, state.layout.scale),
            top + state.layout.item - px(2, state.layout.scale),
        );
    }

    let action_top = action_top(state);
    let action_rect = RECT {
        left: px(8, state.layout.scale),
        top: action_top,
        right: state.layout.left - px(8, state.layout.scale),
        bottom: action_top + state.layout.item - px(4, state.layout.scale),
    };
    let action_hit = if state.mode == MenuMode::AllPrograms {
        Hit::Back
    } else {
        Hit::AllPrograms
    };
    let selected = state.hover == action_hit;
    if selected {
        fill(hdc, &action_rect, state.theme.hover);
    }
    SelectObject(hdc, state.font_bold);
    let _ = SetTextColor(
        hdc,
        COLORREF(if selected {
            state.theme.hover_text
        } else {
            state.theme.text
        }),
    );
    let label = if state.mode == MenuMode::AllPrograms {
        "Назад"
    } else {
        "Все программы"
    };
    draw_text(
        hdc,
        label,
        px(18, state.layout.scale),
        action_top,
        state.layout.left - px(28, state.layout.scale),
        action_rect.bottom,
    );
    if state.mode == MenuMode::Home {
        draw_text(
            hdc,
            "›",
            state.layout.left - px(28, state.layout.scale),
            action_top,
            state.layout.left - px(10, state.layout.scale),
            action_rect.bottom,
        );
    }
    SelectObject(hdc, old_font);
}

unsafe fn paint_right(hdc: HDC, state: &mut MenuState, rect: &RECT) {
    if state.mode == MenuMode::AllPrograms {
        paint_programs(hdc, state, rect);
        return;
    }
    let right = RECT {
        left: state.layout.left,
        top: state.layout.header,
        right: rect.right - 1,
        bottom: rect.bottom - state.layout.footer,
    };
    fill(hdc, &right, state.theme.right);

    let old_font = SelectObject(hdc, state.font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    for (index, place) in state.model.places.iter().enumerate() {
        let top = state.layout.header + px(12, state.layout.scale) + index as i32 * state.layout.place;
        let item_rect = RECT {
            left: state.layout.left + px(8, state.layout.scale),
            top,
            right: rect.right - px(10, state.layout.scale),
            bottom: top + state.layout.place - px(4, state.layout.scale),
        };
        let selected = state.hover == Hit::Place(index);
        if selected {
            fill(hdc, &item_rect, state.theme.hover);
        }
        let icon_path = place_icon_path(place);
        let icon = state.icons.small(&icon_path);
        draw_icon(
            hdc,
            icon,
            state.layout.left + px(16, state.layout.scale),
            top + (state.layout.place - state.layout.small_icon) / 2 - px(2, state.layout.scale),
            state.layout.small_icon,
        );
        let _ = SetTextColor(
            hdc,
            COLORREF(if selected {
                state.theme.hover_text
            } else {
                state.theme.text
            }),
        );
        draw_text(
            hdc,
            &place.title,
            state.layout.left + px(16, state.layout.scale) + state.layout.small_icon + px(10, state.layout.scale),
            top,
            rect.right - px(12, state.layout.scale),
            item_rect.bottom,
        );
    }
    SelectObject(hdc, old_font);
}

unsafe fn paint_programs(hdc: HDC, state: &mut MenuState, rect: &RECT) {
    if state.mode != MenuMode::AllPrograms {
        return;
    }
    let panel = RECT {
        left: state.layout.left,
        top: state.layout.header,
        right: rect.right - 1,
        bottom: rect.bottom - state.layout.footer,
    };
    fill(hdc, &panel, state.theme.right);

    let old_font = SelectObject(hdc, state.font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let list_top = list_top(state);
    let visible = program_visible_count(state);
    let first = (state.scroll / state.layout.item).max(0) as usize;
    for offset in 0..visible {
        let index = first + offset;
        let Some(item) = state.program_items.get(index) else {
            break;
        };
        let top = list_top + offset as i32 * state.layout.item;
        let item_rect = RECT {
            left: state.layout.left + px(8, state.layout.scale),
            top,
            right: rect.right - px(8, state.layout.scale),
            bottom: top + state.layout.item - px(2, state.layout.scale),
        };
        let selected = state.hover == Hit::Program(index);
        if selected {
            fill(hdc, &item_rect, state.theme.hover);
        }
        let icon = state.icons.large(&item.path);
        let icon_y = top + (state.layout.item - state.layout.icon) / 2;
        draw_icon(
            hdc,
            icon,
            state.layout.left + px(16, state.layout.scale),
            icon_y,
            state.layout.icon,
        );
        let _ = SetTextColor(
            hdc,
            COLORREF(if selected {
                state.theme.hover_text
            } else {
                state.theme.text
            }),
        );
        draw_text(
            hdc,
            &item.title,
            state.layout.left + px(16, state.layout.scale) + state.layout.icon + px(10, state.layout.scale),
            top,
            rect.right - px(14, state.layout.scale),
            top + state.layout.item - px(2, state.layout.scale),
        );
    }
    SelectObject(hdc, old_font);
}

unsafe fn paint_footer(hdc: HDC, state: &MenuState, rect: &RECT) {
    let footer = RECT {
        left: 0,
        top: rect.bottom - state.layout.footer,
        right: rect.right,
        bottom: rect.bottom,
    };
    fill(hdc, &footer, state.theme.background);
    let old_font = SelectObject(hdc, state.font);
    let _ = SetBkMode(hdc, TRANSPARENT);

    let log_rect = RECT {
        left: px(12, state.layout.scale),
        top: rect.bottom - state.layout.footer + px(8, state.layout.scale),
        right: px(210, state.layout.scale),
        bottom: rect.bottom - px(8, state.layout.scale),
    };
    let off_rect = RECT {
        left: rect.right - px(190, state.layout.scale),
        top: log_rect.top,
        right: rect.right - px(12, state.layout.scale),
        bottom: log_rect.bottom,
    };
    if state.hover == Hit::LogOff {
        fill(hdc, &log_rect, state.theme.hover);
    }
    if state.hover == Hit::ShutDown {
        fill(hdc, &off_rect, state.theme.hover);
    }
    let _ = SetTextColor(hdc, COLORREF(state.theme.text));
    draw_text(hdc, "Выход из системы", log_rect.left + px(8, state.layout.scale), log_rect.top, log_rect.right, log_rect.bottom);
    draw_text(
        hdc,
        "Выключение",
        off_rect.left + px(8, state.layout.scale),
        off_rect.top,
        off_rect.right - px(22, state.layout.scale),
        off_rect.bottom,
    );
    draw_text(
        hdc,
        "›",
        off_rect.right - px(22, state.layout.scale),
        off_rect.top,
        off_rect.right - px(6, state.layout.scale),
        off_rect.bottom,
    );
    SelectObject(hdc, old_font);
}

unsafe fn paint_border(hdc: HDC, state: &MenuState, rect: &RECT) {
    let brush_color = state.theme.border;
    let top = RECT { left: 0, top: 0, right: rect.right, bottom: 1 };
    let bottom = RECT { left: 0, top: rect.bottom - 1, right: rect.right, bottom: rect.bottom };
    let left = RECT { left: 0, top: 0, right: 1, bottom: rect.bottom };
    let right = RECT { left: rect.right - 1, top: 0, right: rect.right, bottom: rect.bottom };
    fill(hdc, &top, brush_color);
    fill(hdc, &bottom, brush_color);
    fill(hdc, &left, brush_color);
    fill(hdc, &right, brush_color);
}

unsafe fn fill(hdc: HDC, rect: &RECT, color: u32) {
    let brush = CreateSolidBrush(COLORREF(color));
    let _ = FillRect(hdc, rect, brush);
    let _ = DeleteObject(brush);
}

unsafe fn draw_text(hdc: HDC, text: &str, left: i32, top: i32, right: i32, bottom: i32) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT { left, top, right, bottom };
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

fn list_top(state: &MenuState) -> i32 {
    state.layout.header + px(8, state.layout.scale)
}

fn action_top(state: &MenuState) -> i32 {
    state.layout.height - state.layout.footer - state.layout.search - state.layout.item - px(16, state.layout.scale)
}

fn visible_count(state: &MenuState) -> usize {
    let top = list_top(state);
    let bottom = action_top(state) - px(6, state.layout.scale);
    ((bottom - top) / state.layout.item).max(1) as usize
}

fn program_visible_count(state: &MenuState) -> usize {
    let top = list_top(state);
    let bottom = state.layout.height - state.layout.footer - px(8, state.layout.scale);
    ((bottom - top) / state.layout.item).max(1) as usize
}

unsafe fn clamp_scroll(state: &mut MenuState) {
    let visible = program_visible_count(state) as i32;
    let max_first = (state.program_items.len() as i32 - visible).max(0);
    let max_scroll = max_first * state.layout.item;
    if state.scroll > max_scroll {
        state.scroll = max_scroll;
    }
}

unsafe fn invalidate_hit(hwnd: HWND, state: &MenuState, hit: Hit) {
    if let Some(rect) = hit_rect(hwnd, state, hit) {
        let _ = InvalidateRect(hwnd, Some(&rect), false);
    }
}

unsafe fn hit_rect(hwnd: HWND, state: &MenuState, hit: Hit) -> Option<RECT> {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    match hit {
        Hit::None => None,
        Hit::Program(index) => {
            let visible = program_visible_count(state);
            let first = (state.scroll / state.layout.item).max(0) as usize;
            if index < first || index >= first + visible {
                return None;
            }
            let top = list_top(state) + (index - first) as i32 * state.layout.item;
            Some(RECT {
                left: state.layout.left + px(8, state.layout.scale),
                top,
                right: rect.right - px(8, state.layout.scale),
                bottom: top + state.layout.item,
            })
        }
        Hit::Left(index) => {
            if index >= visible_count(state) {
                return None;
            }
            let top = list_top(state) + index as i32 * state.layout.item;
            Some(RECT {
                left: px(8, state.layout.scale),
                top,
                right: state.layout.left - px(8, state.layout.scale),
                bottom: top + state.layout.item,
            })
        }
        Hit::AllPrograms | Hit::Back => {
            let top = action_top(state);
            Some(RECT {
                left: px(8, state.layout.scale),
                top,
                right: state.layout.left - px(8, state.layout.scale),
                bottom: top + state.layout.item,
            })
        }
        Hit::Place(index) => {
            let top = state.layout.header + px(12, state.layout.scale) + index as i32 * state.layout.place;
            Some(RECT {
                left: state.layout.left + px(8, state.layout.scale),
                top,
                right: rect.right - px(10, state.layout.scale),
                bottom: top + state.layout.place,
            })
        }
        Hit::LogOff => Some(RECT {
            left: px(12, state.layout.scale),
            top: rect.bottom - state.layout.footer + px(8, state.layout.scale),
            right: px(210, state.layout.scale),
            bottom: rect.bottom - px(8, state.layout.scale),
        }),
        Hit::ShutDown => Some(RECT {
            left: rect.right - px(190, state.layout.scale),
            top: rect.bottom - state.layout.footer + px(8, state.layout.scale),
            right: rect.right - px(12, state.layout.scale),
            bottom: rect.bottom - px(8, state.layout.scale),
        }),
    }
}

unsafe fn hit_test(hwnd: HWND, state: &MenuState, x: i32, y: i32) -> Hit {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    if y >= rect.bottom - state.layout.footer {
        if x < px(230, state.layout.scale) {
            return Hit::LogOff;
        }
        if x > rect.right - px(210, state.layout.scale) {
            return Hit::ShutDown;
        }
        return Hit::None;
    }
    if y < state.layout.header {
        return Hit::None;
    }
    if x < state.layout.left {
        let action = action_top(state);
        if y >= action && y <= action + state.layout.item {
            return if state.mode == MenuMode::AllPrograms {
                Hit::Back
            } else {
                Hit::AllPrograms
            };
        }
        let list_top = list_top(state);
        if y >= list_top && y < action {
            let index = ((y - list_top) / state.layout.item) as usize;
            if index < state.left_items.len() && index < visible_count(state) {
                return Hit::Left(index);
            }
        }
        return Hit::None;
    }
    if state.mode == MenuMode::AllPrograms {
        let list_top = list_top(state);
        let bottom = state.layout.height - state.layout.footer - px(8, state.layout.scale);
        if y >= list_top && y < bottom {
            let index = ((y - list_top + state.scroll) / state.layout.item) as usize;
            if index < state.program_items.len() {
                return Hit::Program(index);
            }
        }
        return Hit::None;
    }
    let index = (y - state.layout.header - px(12, state.layout.scale)) / state.layout.place;
    if index >= 0 && (index as usize) < state.model.places.len() {
        Hit::Place(index as usize)
    } else {
        Hit::None
    }
}

unsafe fn activate_hit(hwnd: HWND, x: i32, y: i32) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    if state.animation.is_closing() {
        return;
    }
    match hit_test(hwnd, state, x, y) {
        Hit::Left(index) => {
            if let Some(item) = state.left_items.get(index) {
                let path = item.path.clone();
                begin_close_animation(hwnd);
                launch_path(&path);
            }
        }
        Hit::Program(index) => {
            if let Some(item) = state.program_items.get(index) {
                let path = item.path.clone();
                begin_close_animation(hwnd);
                launch_path(&path);
            }
        }
        Hit::AllPrograms => show_all_programs(hwnd, state),
        Hit::Back => show_home(hwnd, state),
        Hit::Place(index) => {
            if let Some(place) = state.model.places.get(index).cloned() {
                begin_close_animation(hwnd);
                launch_place(&place);
            }
        }
        Hit::LogOff => {
            begin_close_animation(hwnd);
            PowerAction::log_off();
        }
        Hit::ShutDown => show_power_menu(hwnd),
        Hit::None => {}
    }
}

unsafe fn show_power_menu(hwnd: HWND) {
    if let Some(state) = state_mut(hwnd) {
        state.popup_open = true;
    }
    let mut rect = windows::Win32::Foundation::RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect);
    let footer = state_mut(hwnd)
        .map(|state| state.layout.footer)
        .unwrap_or(52);
    let command = PowerMenu::show(hwnd, rect.right - 12, rect.bottom - footer);
    if let Some(state) = state_mut(hwnd) {
        state.popup_open = false;
    }
    if command == PowerCommand::None {
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(state_search(hwnd));
        return;
    }
    begin_close_animation(hwnd);
    match command {
        PowerCommand::Lock => PowerAction::lock(),
        PowerCommand::Sleep => PowerAction::sleep(),
        PowerCommand::Hibernate => PowerAction::hibernate(),
        PowerCommand::Restart => PowerAction::restart(),
        PowerCommand::ShutDown => PowerAction::shut_down(),
        PowerCommand::None => {}
    }
}

unsafe fn show_all_programs(hwnd: HWND, state: &mut MenuState) {
    state.mode = MenuMode::AllPrograms;
    state.scroll = 0;
    state.left_items = state.model.left_programs.clone();
    state.program_items = catalog_programs(state);
    let _ = SetWindowTextW(state.search, w!(""));
    let _ = InvalidateRect(hwnd, None, true);
}

unsafe fn show_home(hwnd: HWND, state: &mut MenuState) {
    state.mode = MenuMode::Home;
    state.scroll = 0;
    state.left_items = state.model.left_programs.clone();
    state.program_items.clear();
    let _ = SetWindowTextW(state.search, w!(""));
    let _ = InvalidateRect(hwnd, None, true);
}

fn catalog_programs(state: &MenuState) -> Vec<MenuProgram> {
    state
        .model
        .catalog
        .entries()
        .iter()
        .map(|entry| MenuProgram {
            title: entry.name.clone(),
            path: entry.path.clone(),
        })
        .collect()
}

unsafe fn pin_from_menu(hwnd: HWND, x: i32, y: i32) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let item = match hit_test(hwnd, state, x, y) {
        Hit::Left(index) => state.left_items.get(index).cloned(),
        Hit::Program(index) => state.program_items.get(index).cloned(),
        _ => None,
    };
    let Some(item) = item else {
        return;
    };
    let target = TaskbarPins::resolve_target(&item.path);
    let pinned = TaskbarPins::is_pinned(&target);
    state.popup_open = true;
    let command = StartMenuItemMenu::show(hwnd, pinned);
    if let Some(state) = state_mut(hwnd) {
        state.popup_open = false;
    }
    match command {
        ItemCommand::Pin => {
            let _ = TaskbarPins::pin(&item.title, &target);
        }
        ItemCommand::Unpin => {
            let _ = TaskbarPins::unpin(&target);
        }
        ItemCommand::None => {}
    }
    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(state_search(hwnd));
}

unsafe fn state_search(hwnd: HWND) -> HWND {
    state_mut(hwnd)
        .map(|state| state.search)
        .unwrap_or_default()
}

unsafe fn handle_menu_key(hwnd: HWND, key: u32) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let previous = state.hover;
    if state.mode == MenuMode::AllPrograms {
        let count = state.program_items.len();
        if count == 0 {
            return;
        }
        let current = match state.hover {
            Hit::Program(index) => index,
            _ => 0,
        };
        let next = if key == VK_DOWN.0 as u32 {
            (current + 1).min(count - 1)
        } else if key == VK_UP.0 as u32 {
            current.saturating_sub(1)
        } else {
            current
        };
        state.hover = Hit::Program(next);
        ensure_program_visible(state, next);
    } else if key == VK_RIGHT.0 as u32 {
        state.hover = Hit::Place(0);
    } else if key == VK_LEFT.0 as u32 {
        state.hover = Hit::Left(0);
    } else {
        let places = matches!(state.hover, Hit::Place(_));
        if places {
            let count = state.model.places.len();
            let current = match state.hover {
                Hit::Place(index) => index,
                _ => 0,
            };
            let next = if key == VK_DOWN.0 as u32 {
                (current + 1).min(count.saturating_sub(1))
            } else if key == VK_UP.0 as u32 {
                current.saturating_sub(1)
            } else {
                current
            };
            state.hover = Hit::Place(next);
        } else {
            let count = state.left_items.len();
            if count == 0 {
                return;
            }
            let current = match state.hover {
                Hit::Left(index) => index,
                _ => 0,
            };
            let next = if key == VK_DOWN.0 as u32 {
                (current + 1).min(count - 1)
            } else if key == VK_UP.0 as u32 {
                current.saturating_sub(1)
            } else {
                current
            };
            state.hover = Hit::Left(next);
        }
    }
    invalidate_hit(hwnd, state, previous);
    invalidate_hit(hwnd, state, state.hover);
}

unsafe fn ensure_program_visible(state: &mut MenuState, index: usize) {
    let visible = program_visible_count(state).max(1);
    let first = (state.scroll / state.layout.item).max(0) as usize;
    if index < first {
        state.scroll = index as i32 * state.layout.item;
    } else if index >= first + visible {
        state.scroll = (index + 1 - visible) as i32 * state.layout.item;
    }
}

unsafe fn activate_selection(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let item = match state.hover {
        Hit::Left(index) => state.left_items.get(index),
        Hit::Program(index) => state.program_items.get(index),
        _ => None,
    }
    .or_else(|| {
        if state.mode == MenuMode::AllPrograms {
            state.program_items.first()
        } else {
            state.left_items.first()
        }
    });
    if let Some(item) = item {
        let path = item.path.clone();
        begin_close_animation(hwnd);
        launch_path(&path);
        return;
    }
    if let Hit::Place(index) = state.hover {
        if let Some(place) = state.model.places.get(index).cloned() {
            begin_close_animation(hwnd);
            launch_place(&place);
        }
    }
}

unsafe fn apply_search(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let query = read_window_text(state.search);
    state.scroll = 0;
    if query.trim().is_empty() {
        state.left_items = state.model.left_programs.clone();
        if state.mode == MenuMode::AllPrograms {
            state.program_items = catalog_programs(state);
        }
    } else {
        state.mode = MenuMode::AllPrograms;
        state.program_items = state.model.search(&query);
        for file in state.files.search(&query) {
            state.program_items.push(MenuProgram {
                title: file.title,
                path: file.path,
            });
        }
        state.hover = if state.program_items.is_empty() {
            Hit::None
        } else {
            Hit::Program(0)
        };
    }
    let _ = InvalidateRect(hwnd, None, false);
}

unsafe extern "system" fn search_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();
    let old = state_mut(parent)
        .map(|state| state.old_search_proc)
        .unwrap_or(0);

    if message == WM_KEYDOWN {
        if wparam.0 == VK_ESCAPE.0 as usize {
            if let Some(state) = state_mut(parent) {
                if state.mode == MenuMode::AllPrograms {
                    show_home(parent, state);
                    return LRESULT(0);
                }
            }
            begin_close_animation(parent);
            return LRESULT(0);
        }
        if wparam.0 == VK_RETURN.0 as usize {
            activate_selection(parent);
            return LRESULT(0);
        }
        let key = wparam.0 as u16;
        if key == VK_UP.0 || key == VK_DOWN.0 || key == VK_LEFT.0 || key == VK_RIGHT.0 {
            handle_menu_key(parent, key as u32);
            return LRESULT(0);
        }
    }

    if old == 0 {
        DefWindowProcW(hwnd, message, wparam, lparam)
    } else {
        CallWindowProcW(Some(std::mem::transmute(old)), hwnd, message, wparam, lparam)
    }
}

fn place_icon_path(place: &MenuPlace) -> PathBuf {
    if place.title.starts_with("Выполнить") {
        if let Some(windir) = std::env::var_os("WINDIR") {
            return PathBuf::from(windir).join(r"System32\shell32.dll");
        }
    }
    if place.title == "Мой компьютер" {
        return PathBuf::from(crate::shell_icon::COMPUTER_ICON);
    }
    if place.title == "Панель управления" {
        if let Some(windir) = std::env::var_os("WINDIR") {
            return PathBuf::from(windir).join(r"System32\control.exe");
        }
    }
    place.path.clone()
}

fn launch_place(place: &MenuPlace) {
    if place.title.starts_with("Выполнить") {
        if let Some(windir) = std::env::var_os("WINDIR") {
            let rundll = PathBuf::from(&windir).join(r"System32\rundll32.exe");
            launch_with_args(&rundll, "shell32.dll,#61");
        }
        return;
    }
    if place.title == "Мой компьютер" {
        if let Some(windir) = std::env::var_os("WINDIR") {
            let explorer = PathBuf::from(windir).join("explorer.exe");
            launch_with_args(&explorer, "shell:MyComputerFolder");
        }
        return;
    }
    if place.title == "Панель управления" {
        if let Some(windir) = std::env::var_os("WINDIR") {
            launch_path(&PathBuf::from(windir).join(r"System32\control.exe"));
        }
        return;
    }
    launch_path(&place.path);
}

pub fn launch_path(path: &PathBuf) {
    launch_with_args(path, "");
}

fn launch_with_args(path: &Path, args: &str) {
    let wide = to_wide(&path.to_string_lossy());
    let args_wide = to_wide(args);
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            if args.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(args_wide.as_ptr())
            },
            None,
            SW_SHOWNORMAL,
        );
    }
}

unsafe fn begin_open_animation(hwnd: HWND) {
    let Some((x, y, width, height, _)) = menu_rect(hwnd) else {
        return;
    };
    let visible = windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool();
    let from_alpha = if visible { current_alpha(hwnd) } else { 0 };
    stop_animation(hwnd);
    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
    if !animations_enabled() || from_alpha >= 255 {
        set_alpha(hwnd, 255);
        let _ = ShowWindow(hwnd, SW_SHOW);
        return;
    }
    set_alpha(hwnd, from_alpha);
    let _ = ShowWindow(hwnd, SW_SHOW);
    if let Some(state) = state_mut(hwnd) {
        state.animation.begin(from_alpha);
    }
    let _ = SetTimer(hwnd, TIMER_ANIM, 10, None);
}

unsafe fn begin_close_animation(hwnd: HWND) {
    if !windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() {
        stop_animation(hwnd);
        return;
    }
    if state_mut(hwnd)
        .map(|state| state.animation.is_closing())
        .unwrap_or(false)
    {
        return;
    }
    if !animations_enabled() {
        hide_now(hwnd);
        return;
    }
    let from_alpha = current_alpha(hwnd);
    if from_alpha == 0 {
        hide_now(hwnd);
        return;
    }
    stop_animation(hwnd);
    if let Some(state) = state_mut(hwnd) {
        state.animation.begin_close(from_alpha);
    }
    let _ = SetTimer(hwnd, TIMER_ANIM, 10, None);
}

unsafe fn step_animation(hwnd: HWND) {
    let Some(state) = state_mut(hwnd) else {
        return;
    };
    let closing = state.animation.is_closing();
    let Some(frame) = state.animation.frame() else {
        let _ = KillTimer(hwnd, TIMER_ANIM);
        return;
    };
    set_alpha(hwnd, frame.alpha);
    if frame.done {
        let _ = KillTimer(hwnd, TIMER_ANIM);
        if closing {
            hide_now(hwnd);
        } else {
            set_alpha(hwnd, 255);
        }
    }
}

unsafe fn stop_animation(hwnd: HWND) {
    let _ = KillTimer(hwnd, TIMER_ANIM);
    if let Some(state) = state_mut(hwnd) {
        state.animation.stop();
    }
}

unsafe fn hide_now(hwnd: HWND) {
    stop_animation(hwnd);
    set_alpha(hwnd, 255);
    let _ = ShowWindow(hwnd, SW_HIDE);
}

unsafe fn set_alpha(hwnd: HWND, alpha: u8) {
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
}

unsafe fn current_alpha(hwnd: HWND) -> u8 {
    let mut alpha = 255u8;
    let mut flags = windows::Win32::UI::WindowsAndMessaging::LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
    if GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)).is_ok() {
        alpha
    } else {
        255
    }
}

fn animations_enabled() -> bool {
    let mut enabled = windows::Win32::Foundation::BOOL(1);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && enabled.as_bool()
}

unsafe fn menu_rect(hwnd: HWND) -> Option<(i32, i32, i32, i32, f32)> {
    let state = state_mut(hwnd)?;
    let width = state.layout.width;
    let height = state.layout.height;
    let scale = state.layout.scale;
    let mut work = RECT::default();
    let _ = SystemParametersInfoW(
        SPI_GETWORKAREA,
        0,
        Some(&mut work as *mut RECT as *mut _),
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
    );
    if work.right <= work.left {
        work.right = GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN);
        work.bottom = GetSystemMetrics(SM_CYSCREEN);
    }
    let mut x = work.left + px(8, scale);
    if x + width > work.right - px(8, scale) {
        x = (work.right - width - px(8, scale)).max(work.left);
    }
    let y = work.bottom - height - px(8, scale);
    Some((x, y, width, height, scale))
}

unsafe fn force_foreground(hwnd: HWND) {
    let foreground = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
    let current_thread = windows::Win32::System::Threading::GetCurrentThreadId();
    let foreground_thread =
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(foreground, None);
    if foreground_thread != 0 && foreground_thread != current_thread {
        let _ = windows::Win32::System::Threading::AttachThreadInput(
            current_thread,
            foreground_thread,
            true,
        );
        let _ = SetForegroundWindow(hwnd);
        let _ = windows::Win32::System::Threading::AttachThreadInput(
            current_thread,
            foreground_thread,
            false,
        );
    } else {
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe fn read_window_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let read = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..read as usize])
}

unsafe fn state_mut(hwnd: HWND) -> Option<&'static mut MenuState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MenuState;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe fn free_state(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MenuState;
    if ptr.is_null() {
        return;
    }
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    let state = Box::from_raw(ptr);
    let _ = DeleteObject(state.font);
    let _ = DeleteObject(state.font_bold);
    let _ = DeleteObject(state.font_title);
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

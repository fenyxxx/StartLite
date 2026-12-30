use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIIF_INFO, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetMessageW, KillTimer, LoadCursorW, LoadIconW, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, SetTimer, TrackPopupMenu, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, CW_USEDEFAULT, IDC_ARROW, IDI_APPLICATION, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};

use crate::popup_place::PopupPlace;


use crate::autostart::Autostart;
use crate::shell_taskbar::ShellTaskbar;
use crate::start_menu_window::StartMenuWindow;
use crate::taskbar_window::WM_STARTLITE_START_CLICK;
use crate::taskbar_window::{TaskbarWindow, WM_STARTLITE_TASKBAR_MENU};
use crate::toast_activation::{ToastActivation, TIMER_TOAST, WM_STARTLITE_TOAST_CLICK};
use crate::tray_system_icons::{TraySystemIcons, WM_STARTLITE_TRAY_ICON};
use crate::win_key_hook::{
    hotkey_message, WinKeyHook, WM_STARTLITE_BACKUP, WM_STARTLITE_EMERGENCY, WM_STARTLITE_TOGGLE,
};

const CLASS_NAME: PCWSTR = w!("StartLiteTrayWindow");
const TRAY_ID: u32 = 1;
const TRAY_CALLBACK: u32 = WM_APP + 20;
const MENU_OPEN: usize = 2001;
const MENU_HOOK: usize = 2002;
const MENU_AUTOSTART: usize = 2003;
const MENU_EXIT: usize = 2004;
const TIMER_TRAY_ICONS: usize = 10;

pub struct TrayApp {
    menu: StartMenuWindow,
    taskbar: TaskbarWindow,
    hook: Option<WinKeyHook>,
    toast: Option<ToastActivation>,
    tray_icons: Option<TraySystemIcons>,
}

impl TrayApp {
    pub fn run() -> Result<(), String> {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetProcessDPIAware();
        }

        register_class()?;
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                CLASS_NAME,
                w!("StartLite"),
                WS_OVERLAPPED,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                None,
                None,
                GetModuleHandleW(None).unwrap_or_default(),
                None,
            )
            .map_err(|error| format!("Не удалось создать окно трея: {error}"))?
        };

        let menu = StartMenuWindow::create()?;
        let taskbar = TaskbarWindow::create(hwnd)?;
        let hook = WinKeyHook::install(hwnd)?;
        let toast = ToastActivation::install(hwnd).ok();
        let tray_icons = TraySystemIcons::install(hwnd).ok();
        let app = Box::new(Self {
            menu,
            taskbar,
            hook: Some(hook),
            toast,
            tray_icons,
        });
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                Box::into_raw(app) as isize,
            );
        }

        add_tray_icon(hwnd)?;
        unsafe {
            let _ = SetTimer(hwnd, TIMER_TRAY_ICONS, 2000, None);
        }
        message_loop();
        Ok(())
    }
}

fn register_class() -> Result<(), String> {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(tray_proc),
        hInstance: unsafe { GetModuleHandleW(None).unwrap_or_default().into() },
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&class) };
    if atom == 0 {
        return Err("Не удалось зарегистрировать класс окна трея".into());
    }
    Ok(())
}

fn message_loop() {
    unsafe {
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn tray_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_STARTLITE_TOGGLE | WM_STARTLITE_BACKUP => {
            if let Some(app) = app_mut(hwnd) {
                app.menu.toggle();
            }
            LRESULT(0)
        }
        WM_STARTLITE_START_CLICK => {
            if let Some(app) = app_mut(hwnd) {
                app.menu.toggle_from_start_button();
            }
            LRESULT(0)
        }
        WM_STARTLITE_EMERGENCY => {
            if let Some(app) = app_mut(hwnd) {
                disable_hook(app);
                ShellTaskbar::show();
                let _ = app.taskbar;
                show_balloon(
                    hwnd,
                    "StartLite",
                    "Перехват Win отключён. Системная панель задач снова доступна.",
                );
            }
            LRESULT(0)
        }
        WM_STARTLITE_TASKBAR_MENU => {
            show_context_menu(hwnd);
            LRESULT(0)
        }
        WM_STARTLITE_TOAST_CLICK => {
            if let Some(app) = app_mut(hwnd) {
                if app.toast.is_some() {
                    ToastActivation::note_click(hwnd, wparam.0 as i32, lparam.0 as i32);
                }
            }
            LRESULT(0)
        }
        WM_STARTLITE_TRAY_ICON => {
            TraySystemIcons::open(wparam.0);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_TOAST {
                ToastActivation::finish(hwnd);
            }
            if wparam.0 == TIMER_TRAY_ICONS {
                TraySystemIcons::refresh();
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if let Some(custom) = hotkey_message(wparam) {
                return tray_proc(hwnd, custom, wparam, lparam);
            }
            LRESULT(0)
        }
        TRAY_CALLBACK => {
            match lparam.0 as u32 {
                WM_LBUTTONUP => {
                    if let Some(app) = app_mut(hwnd) {
                        app.menu.toggle();
                    }
                }
                WM_RBUTTONUP => show_context_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            handle_menu_command(hwnd, wparam.0 & 0xFFFF);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_TRAY_ICONS);
            remove_tray_icon(hwnd);
            free_app(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn handle_menu_command(hwnd: HWND, command: usize) {
    unsafe {
        let Some(app) = app_mut(hwnd) else {
            return;
        };
        match command {
            MENU_OPEN => app.menu.show(),
            MENU_HOOK => {
                if app.hook.as_ref().map(|hook| hook.is_installed()).unwrap_or(false) {
                    disable_hook(app);
                } else if let Some(hook) = app.hook.as_mut() {
                    let _ = hook.reinstall();
                } else if let Ok(hook) = WinKeyHook::install(hwnd) {
                    app.hook = Some(hook);
                }
            }
            MENU_AUTOSTART => {
                let enabled = Autostart::is_enabled();
                let _ = Autostart::set_enabled(!enabled);
            }
            MENU_EXIT => {
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

fn show_context_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let hook_enabled = app_mut(hwnd)
            .and_then(|app| app.hook.as_ref())
            .map(|hook| hook.is_installed())
            .unwrap_or(false);
        let autostart = Autostart::is_enabled();

        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Открыть меню"));
        let _ = AppendMenuW(
            menu,
            MF_STRING | if hook_enabled { MF_CHECKED } else { MF_UNCHECKED },
            MENU_HOOK,
            w!("Перехват клавиши Win"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if autostart { MF_CHECKED } else { MF_UNCHECKED },
            MENU_AUTOSTART,
            w!("Автозапуск"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, w!("Выход"));

        let place = PopupPlace::at_cursor();
        let mut flags = TPM_LEFTALIGN | TPM_RIGHTBUTTON;
        if place.bottom_align {
            flags |= TPM_BOTTOMALIGN;
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, flags, place.x, place.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
    }
}

fn disable_hook(app: &mut TrayApp) {
    app.menu.hide();
    if let Some(hook) = app.hook.as_mut() {
        hook.uninstall();
    }
}

fn add_tray_icon(hwnd: HWND) -> Result<(), String> {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY_CALLBACK,
        hIcon: unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() },
        ..Default::default()
    };
    write_tip(&mut data.szTip, "StartLite");
    let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
    if !ok.as_bool() {
        return Err("Не удалось добавить значок в трей".into());
    }
    Ok(())
}

fn show_balloon(hwnd: HWND, title: &str, text: &str) {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO,
        ..Default::default()
    };
    write_info_title(&mut data.szInfoTitle, title);
    write_info(&mut data.szInfo, text);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

fn write_tip(buffer: &mut [u16; 128], text: &str) {
    for (index, unit) in text.encode_utf16().take(127).enumerate() {
        buffer[index] = unit;
    }
}

fn write_info_title(buffer: &mut [u16; 64], text: &str) {
    for (index, unit) in text.encode_utf16().take(63).enumerate() {
        buffer[index] = unit;
    }
}

fn write_info(buffer: &mut [u16; 256], text: &str) {
    for (index, unit) in text.encode_utf16().take(255).enumerate() {
        buffer[index] = unit;
    }
}

unsafe fn app_mut(hwnd: HWND) -> Option<&'static mut TrayApp> {
    let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
    ) as *mut TrayApp;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe fn free_app(hwnd: HWND) {
    let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
    ) as *mut TrayApp;
    if ptr.is_null() {
        return;
    }
    windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
        0,
    );
    let mut app = Box::from_raw(ptr);
    if let Some(hook) = app.hook.as_mut() {
        hook.uninstall();
    }
    if let Some(toast) = app.toast.as_mut() {
        toast.uninstall();
    }
    if let Some(tray_icons) = app.tray_icons.as_mut() {
        tray_icons.uninstall();
    }
    let _ = &app.taskbar;
}

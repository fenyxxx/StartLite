use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN,
    VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

pub const WM_STARTLITE_TOGGLE: u32 = WM_APP + 1;
pub const WM_STARTLITE_BACKUP: u32 = WM_APP + 2;
pub const WM_STARTLITE_EMERGENCY: u32 = WM_APP + 3;

const HOTKEY_BACKUP: i32 = 1;
const HOTKEY_EMERGENCY: i32 = 2;
const INJECT_MARK: usize = 0x5354_4C54;

static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static WIN_HELD: AtomicBool = AtomicBool::new(false);
static CHORD: AtomicBool = AtomicBool::new(false);
static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);

pub struct WinKeyHook {
    hook: HHOOK,
    hwnd: HWND,
    installed: bool,
}

impl WinKeyHook {
    pub fn install(hwnd: HWND) -> Result<Self, String> {
        TARGET_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
        WIN_HELD.store(false, Ordering::SeqCst);
        CHORD.store(false, Ordering::SeqCst);

        let hook = unsafe {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), None, 0)
                .map_err(|error| format!("Не удалось поставить перехват Win: {error}"))?
        };
        HOOK_HANDLE.store(hook.0 as isize, Ordering::SeqCst);

        register_hotkeys(hwnd)?;

        Ok(Self {
            hook,
            hwnd,
            installed: true,
        })
    }

    pub fn is_installed(&self) -> bool {
        self.installed
    }

    pub fn uninstall(&mut self) {
        if !self.installed {
            return;
        }
        unsafe {
            let _ = UnhookWindowsHookEx(self.hook);
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey(
                self.hwnd,
                HOTKEY_BACKUP,
            );
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey(
                self.hwnd,
                HOTKEY_EMERGENCY,
            );
        }
        HOOK_HANDLE.store(0, Ordering::SeqCst);
        WIN_HELD.store(false, Ordering::SeqCst);
        CHORD.store(false, Ordering::SeqCst);
        self.installed = false;
    }

    pub fn reinstall(&mut self) -> Result<(), String> {
        if self.installed {
            return Ok(());
        }
        let fresh = Self::install(self.hwnd)?;
        *self = fresh;
        Ok(())
    }
}

impl Drop for WinKeyHook {
    fn drop(&mut self) {
        self.uninstall();
    }
}

fn register_hotkeys(hwnd: HWND) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, VK_ESCAPE, VK_SPACE,
    };

    unsafe {
        RegisterHotKey(
            hwnd,
            HOTKEY_BACKUP,
            HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0),
            VK_SPACE.0 as u32,
        )
        .map_err(|error| format!("Не удалось назначить Ctrl+Alt+Space: {error}"))?;

        if let Err(error) = RegisterHotKey(
            hwnd,
            HOTKEY_EMERGENCY,
            HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0),
            VK_ESCAPE.0 as u32,
        ) {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey(hwnd, HOTKEY_BACKUP);
            return Err(format!("Не удалось назначить Ctrl+Alt+Shift+Esc: {error}"));
        }
    }
    Ok(())
}

pub fn hotkey_message(wparam: WPARAM) -> Option<u32> {
    match wparam.0 as i32 {
        HOTKEY_BACKUP => Some(WM_STARTLITE_BACKUP),
        HOTKEY_EMERGENCY => Some(WM_STARTLITE_EMERGENCY),
        _ => None,
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }

    let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    if info.dwExtraInfo == INJECT_MARK {
        return CallNextHookEx(current_hook(), code, wparam, lparam);
    }

    let message = wparam.0 as u32;
    let key_down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
    let key_up = message == WM_KEYUP || message == WM_SYSKEYUP;
    let is_win = info.vkCode == VK_LWIN.0 as u32 || info.vkCode == VK_RWIN.0 as u32;

    if is_win && key_down {
        WIN_HELD.store(true, Ordering::SeqCst);
        return LRESULT(1);
    }

    if WIN_HELD.load(Ordering::SeqCst) && key_down && !is_win {
        if !CHORD.swap(true, Ordering::SeqCst) {
            send_win(true);
        }
        return CallNextHookEx(current_hook(), code, wparam, lparam);
    }

    if is_win && key_up {
        let was_held = WIN_HELD.swap(false, Ordering::SeqCst);
        let was_chord = CHORD.swap(false, Ordering::SeqCst);
        if was_held && was_chord {
            send_win(false);
        } else if was_held {
            let hwnd = HWND(TARGET_HWND.load(Ordering::SeqCst) as *mut _);
            if !hwnd.0.is_null() {
                let _ = PostMessageW(hwnd, WM_STARTLITE_TOGGLE, WPARAM(0), LPARAM(0));
            }
        }
        return LRESULT(1);
    }

    CallNextHookEx(current_hook(), code, wparam, lparam)
}

fn current_hook() -> HHOOK {
    HHOOK(HOOK_HANDLE.load(Ordering::SeqCst) as *mut _)
}

fn send_win(down: bool) {
    let flags = if down {
        Default::default()
    } else {
        KEYEVENTF_KEYUP
    };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(VK_LWIN.0),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECT_MARK,
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

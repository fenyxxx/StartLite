use std::env;
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const APP_KEY: PCWSTR = w!("Software\\StartLite");
const VALUE_NAME: PCWSTR = w!("StartLite");
const INIT_NAME: PCWSTR = w!("AutostartInitialized");

pub struct Autostart;

impl Autostart {
    pub fn current_exe() -> Result<PathBuf, String> {
        env::current_exe().map_err(|error| error.to_string())
    }

    pub fn enable(exe_path: &Path) -> Result<(), String> {
        let quoted = format!("\"{}\"", exe_path.display());
        let mut data: Vec<u16> = quoted.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(data.as_mut_ptr() as *mut u8, data.len() * 2)
        };

        let key = create_key(RUN_KEY)?;
        let status = unsafe {
            RegSetValueExW(key, VALUE_NAME, 0, REG_SZ, Some(bytes))
        };
        close_key(key);
        if status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW вернул код {}", status.0));
        }
        Ok(())
    }

    pub fn disable() -> Result<(), String> {
        let key = match open_key(RUN_KEY, KEY_WRITE) {
            Ok(key) => key,
            Err(_) => return Ok(()),
        };
        let status = unsafe { RegDeleteValueW(key, VALUE_NAME) };
        close_key(key);
        if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
            return Err(format!("RegDeleteValueW вернул код {}", status.0));
        }
        Ok(())
    }

    pub fn is_enabled() -> bool {
        let Ok(key) = open_key(RUN_KEY, KEY_READ) else {
            return false;
        };
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        let status = unsafe {
            RegQueryValueExW(key, VALUE_NAME, None, Some(&mut kind), None, Some(&mut size))
        };
        close_key(key);
        status == ERROR_SUCCESS && size > 2
    }

    pub fn ensure_first_run() -> Result<(), String> {
        if initialized() {
            return Ok(());
        }
        let exe = Self::current_exe()?;
        Self::enable(&exe)?;
        mark_initialized()?;
        Ok(())
    }

    pub fn set_enabled(enabled: bool) -> Result<(), String> {
        if enabled {
            let exe = Self::current_exe()?;
            Self::enable(&exe)
        } else {
            Self::disable()
        }?;
        mark_initialized()
    }
}

fn initialized() -> bool {
    let Ok(key) = open_key(APP_KEY, KEY_READ) else {
        return false;
    };
    let mut kind = REG_VALUE_TYPE::default();
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            INIT_NAME,
            None,
            Some(&mut kind),
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut size),
        )
    };
    close_key(key);
    status == ERROR_SUCCESS && kind == REG_DWORD && data == 1
}

fn mark_initialized() -> Result<(), String> {
    let key = create_key(APP_KEY)?;
    let data = 1u32;
    let bytes = data.to_le_bytes();
    let status = unsafe { RegSetValueExW(key, INIT_NAME, 0, REG_DWORD, Some(&bytes)) };
    close_key(key);
    if status != ERROR_SUCCESS {
        return Err(format!("Не удалось сохранить флаг автозапуска: {}", status.0));
    }
    Ok(())
}

fn create_key(path: PCWSTR) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, path, &mut key) };
    if status != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyW вернул код {}", status.0));
    }
    Ok(key)
}

fn open_key(path: PCWSTR, access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, 0, access, &mut key) };
    if status != ERROR_SUCCESS {
        return Err(format!("RegOpenKeyExW вернул код {}", status.0));
    }
    Ok(key)
}

fn close_key(key: HKEY) {
    unsafe {
        let _ = RegCloseKey(key);
    }
}

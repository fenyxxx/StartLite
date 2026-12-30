use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteKeyW, RegDeleteValueW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_SZ,
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("StartLite");
const APP_KEY: PCWSTR = w!("Software\\StartLite");
const UNINSTALL_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\StartLite");

pub struct RegistryStore;

impl RegistryStore {
    pub fn write_uninstall(install_dir: &str, setup_exe: &str, app_exe: &str) -> Result<(), String> {
        let key = create_key(UNINSTALL_KEY)?;
        let uninstall = format!("\"{setup_exe}\" /uninstall");
        let result = (|| {
            set_sz(key, w!("DisplayName"), "StartLite")?;
            set_sz(key, w!("DisplayVersion"), "0.2.11")?;
            set_sz(key, w!("Publisher"), "StartLite")?;
            set_sz(key, w!("InstallLocation"), install_dir)?;
            set_sz(key, w!("DisplayIcon"), app_exe)?;
            set_sz(key, w!("UninstallString"), &uninstall)?;
            set_dword(key, w!("NoModify"), 1)?;
            set_dword(key, w!("NoRepair"), 1)?;
            Ok(())
        })();
        close_key(key);
        result
    }

    pub fn remove_uninstall() -> Result<(), String> {
        delete_key(UNINSTALL_KEY)
    }

    pub fn remove_autostart() -> Result<(), String> {
        let key = match open_key(RUN_KEY) {
            Ok(key) => key,
            Err(_) => return Ok(()),
        };
        let status = unsafe { RegDeleteValueW(key, RUN_VALUE) };
        close_key(key);
        if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
            return Err(format!("Не удалось снять автозапуск: {}", status.0));
        }
        Ok(())
    }

    pub fn remove_app_key() -> Result<(), String> {
        delete_key(APP_KEY)
    }
}

fn create_key(path: PCWSTR) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, path, &mut key) };
    if status != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyW вернул код {}", status.0));
    }
    Ok(key)
}

fn open_key(path: PCWSTR) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let status = unsafe {
        windows::Win32::System::Registry::RegOpenKeyExW(
            HKEY_CURRENT_USER,
            path,
            0,
            KEY_WRITE,
            &mut key,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!("RegOpenKeyExW вернул код {}", status.0));
    }
    Ok(key)
}

fn delete_key(path: PCWSTR) -> Result<(), String> {
    let status = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, path) };
    if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
        return Err(format!("RegDeleteKeyW вернул код {}", status.0));
    }
    Ok(())
}

fn set_sz(key: HKEY, name: PCWSTR, value: &str) -> Result<(), String> {
    let mut data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = unsafe { std::slice::from_raw_parts(data.as_mut_ptr() as *mut u8, data.len() * 2) };
    let status = unsafe { RegSetValueExW(key, name, 0, REG_SZ, Some(bytes)) };
    if status != ERROR_SUCCESS {
        return Err(format!("RegSetValueExW вернул код {}", status.0));
    }
    Ok(())
}

fn set_dword(key: HKEY, name: PCWSTR, value: u32) -> Result<(), String> {
    let bytes = value.to_le_bytes();
    let status = unsafe { RegSetValueExW(key, name, 0, REG_DWORD, Some(&bytes)) };
    if status != ERROR_SUCCESS {
        return Err(format!("RegSetValueExW вернул код {}", status.0));
    }
    Ok(())
}

fn close_key(key: HKEY) {
    unsafe {
        let _ = RegCloseKey(key);
    }
}

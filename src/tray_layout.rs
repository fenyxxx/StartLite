use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, REG_DWORD, REG_VALUE_TYPE,
};

const APP_KEY: PCWSTR = w!("Software\\StartLite");
const VALUE_NAME: PCWSTR = w!("TrayWidth");

#[derive(Clone, Copy)]
pub struct TrayPlace {
    pub clip_left: i32,
    pub bar_width: i32,
    pub separator_x: i32,
    pub tray_width: i32,
}

pub struct TrayLayout;

impl TrayLayout {
    pub fn load() -> Option<i32> {
        let key = open_key(KEY_READ).ok()?;
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut kind = REG_VALUE_TYPE::default();
        let status = unsafe {
            RegQueryValueExW(
                key,
                VALUE_NAME,
                None,
                Some(&mut kind),
                Some(&mut data as *mut u32 as *mut u8),
                Some(&mut size),
            )
        };
        close_key(key);
        if status != ERROR_SUCCESS || kind != REG_DWORD || data == 0 {
            None
        } else {
            Some(data as i32)
        }
    }

    pub fn save(width: i32) {
        let Ok(key) = create_key() else {
            return;
        };
        let bytes = width.to_le_bytes();
        unsafe {
            let _ = RegSetValueExW(key, VALUE_NAME, 0, REG_DWORD, Some(&bytes));
        }
        close_key(key);
    }

    pub fn desired_width(stored: i32, natural: i32) -> i32 {
        if stored > 0 {
            stored
        } else {
            natural.max(1)
        }
    }

    pub fn clamp(width: i32, screen: i32, natural: i32) -> i32 {
        let natural = natural.max(1);
        let min = 240.min(natural).max(180);
        let max = (screen - 360).max(natural);
        width.clamp(min, max)
    }

    pub fn place(screen: i32, natural_left: i32, tray_width: i32) -> TrayPlace {
        let screen = screen.max(1);
        let natural_left = natural_left.clamp(1, screen - 1);
        let natural = screen - natural_left;
        let tray_width = Self::clamp(tray_width, screen, natural);
        TrayPlace {
            clip_left: natural_left,
            bar_width: natural_left,
            separator_x: natural_left,
            tray_width,
        }
    }
}

fn create_key() -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, APP_KEY, &mut key) };
    if status != ERROR_SUCCESS {
        Err(format!("RegCreateKeyW вернул код {}", status.0))
    } else {
        Ok(key)
    }
}

fn open_key(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, APP_KEY, 0, access, &mut key) };
    if status != ERROR_SUCCESS {
        Err(format!("RegOpenKeyExW вернул код {}", status.0))
    } else {
        Ok(key)
    }
}

fn close_key(key: HKEY) {
    unsafe {
        let _ = RegCloseKey(key);
    }
}

#[cfg(test)]
mod tests {
    use super::TrayLayout;

    #[test]
    fn stored_width_does_not_follow_a_wider_tray() {
        assert_eq!(TrayLayout::desired_width(456, 744), 456);
        let place = TrayLayout::place(1920, 1176, TrayLayout::desired_width(456, 744));
        assert_eq!(place.tray_width, 456);
        assert_eq!(place.bar_width, 1176);
    }
}

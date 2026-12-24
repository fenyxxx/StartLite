use std::collections::HashSet;

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteKeyW, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD,
    REG_SZ, REG_VALUE_TYPE,
};

const ICON_KEY: PCWSTR = w!("Control Panel\\NotifyIconSettings");
const BACKUP_KEY: PCWSTR = w!("Software\\StartLite\\TrayIconBackup");
const MISSING: u32 = 0xFFFF_FFFF;

pub struct TrayIcons {
    candidates: Vec<TrayIcon>,
    applied: usize,
    base_width: i32,
    slot: i32,
}

struct TrayIcon {
    key: String,
    original: Option<u32>,
}

impl TrayIcons {
    pub fn begin(slot: i32) -> Self {
        restore_backup();
        let candidates = overflow_candidates();
        write_backup(&candidates);
        Self {
            candidates,
            applied: 0,
            base_width: 0,
            slot: slot.max(24),
        }
    }

    pub fn set_base_width(&mut self, width: i32) {
        if self.base_width == 0 && width > 0 {
            self.base_width = width;
        }
    }

    pub fn base_width(&self) -> i32 {
        self.base_width
    }

    pub fn fit_count(&self, desired_width: i32) -> usize {
        if self.base_width <= 0 {
            return 0;
        }
        let extra = (desired_width - self.base_width).max(0);
        let count = (extra + self.slot / 2) / self.slot;
        (count as usize).min(self.candidates.len())
    }

    pub fn max_width(&self) -> i32 {
        self.base_width + self.slot * self.candidates.len() as i32
    }

    pub fn apply(&mut self, count: usize) -> bool {
        let count = count.min(self.candidates.len());
        if count == self.applied {
            return false;
        }
        for (index, icon) in self.candidates.iter().enumerate() {
            if index < count {
                set_promoted(&icon.key, 1);
            } else {
                restore_promoted(&icon.key, icon.original);
            }
        }
        self.applied = count;
        true
    }

    pub fn restore(&mut self) {
        for icon in &self.candidates {
            restore_promoted(&icon.key, icon.original);
        }
        self.applied = 0;
        clear_backup();
    }
}

impl Drop for TrayIcons {
    fn drop(&mut self) {
        self.restore();
    }
}

fn overflow_candidates() -> Vec<TrayIcon> {
    let running = running_processes();
    let mut icons = Vec::new();
    for key in icon_keys() {
        let Some(path) = read_sz(&key, w!("ExecutablePath")) else {
            continue;
        };
        let leaf = executable_leaf(&path);
        if leaf.eq_ignore_ascii_case("explorer") || !running.contains(&leaf.to_lowercase()) {
            continue;
        }
        let original = read_dword(&key, w!("IsPromoted"));
        if original == Some(1) {
            continue;
        }
        icons.push(TrayIcon { key, original });
    }
    icons.sort_by(|left, right| left.key.cmp(&right.key));
    icons
}

fn executable_leaf(path: &str) -> String {
    let trimmed = path.rsplit(['\\', '/']).next().unwrap_or(path);
    trimmed
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_string()
}

fn running_processes() -> HashSet<String> {
    let mut names = HashSet::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return names;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|ch| *ch == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                let leaf = name
                    .trim_end_matches(".exe")
                    .trim_end_matches(".EXE")
                    .to_lowercase();
                names.insert(leaf);
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    names
}

fn icon_keys() -> Vec<String> {
    let mut keys = Vec::new();
    let Ok(root) = open_key(ICON_KEY, KEY_READ) else {
        return keys;
    };
    let mut index = 0u32;
    loop {
        let mut name = [0u16; 128];
        let mut len = name.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                root,
                index,
                PWSTR(name.as_mut_ptr()),
                &mut len,
                None,
                PWSTR::null(),
                None,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        keys.push(String::from_utf16_lossy(&name[..len as usize]));
        index += 1;
    }
    close_key(root);
    keys
}

fn set_promoted(key: &str, value: u32) {
    if let Ok(handle) = open_icon_key(key, KEY_WRITE) {
        let bytes = value.to_le_bytes();
        unsafe {
            let _ = RegSetValueExW(handle, w!("IsPromoted"), 0, REG_DWORD, Some(&bytes));
        }
        nudge(handle);
        close_key(handle);
    }
}

fn restore_promoted(key: &str, original: Option<u32>) {
    if let Ok(handle) = open_icon_key(key, KEY_WRITE) {
        unsafe {
            match original {
                Some(value) => {
                    let bytes = value.to_le_bytes();
                    let _ = RegSetValueExW(handle, w!("IsPromoted"), 0, REG_DWORD, Some(&bytes));
                }
                None => {
                    let _ = RegDeleteValueW(handle, w!("IsPromoted"));
                }
            }
        }
        nudge(handle);
        close_key(handle);
    }
}

fn nudge(key: HKEY) {
    let bytes = 1u32.to_le_bytes();
    unsafe {
        let _ = RegSetValueExW(key, w!("StartLiteRefresh"), 0, REG_DWORD, Some(&bytes));
        let _ = RegDeleteValueW(key, w!("StartLiteRefresh"));
    }
}

fn write_backup(icons: &[TrayIcon]) {
    clear_backup();
    let Ok(backup) = create_key(BACKUP_KEY) else {
        return;
    };
    for icon in icons {
        let wide = wide(&icon.key);
        let value = icon.original.unwrap_or(MISSING);
        let bytes = value.to_le_bytes();
        unsafe {
            let _ = RegSetValueExW(backup, PCWSTR(wide.as_ptr()), 0, REG_DWORD, Some(&bytes));
        }
    }
    close_key(backup);
}

fn restore_backup() {
    let Ok(backup) = open_key(BACKUP_KEY, KEY_READ) else {
        return;
    };
    let mut index = 0u32;
    loop {
        let mut name = [0u16; 128];
        let mut name_len = name.len() as u32;
        let mut kind = REG_VALUE_TYPE::default();
        let mut data = [0u8; 4];
        let mut size = data.len() as u32;
        let status = unsafe {
            RegEnumValue(backup, index, &mut name, &mut name_len, &mut kind, &mut data, &mut size)
        };
        if status != ERROR_SUCCESS {
            break;
        }
        if kind == REG_DWORD && size == 4 {
            let value = u32::from_le_bytes(data);
            let key = String::from_utf16_lossy(&name[..name_len as usize]);
            if value == MISSING {
                restore_promoted(&key, None);
            } else {
                restore_promoted(&key, Some(value));
            }
        }
        index += 1;
    }
    close_key(backup);
    clear_backup();
}

fn clear_backup() {
    unsafe {
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, BACKUP_KEY);
    }
}

fn read_dword(key: &str, name: PCWSTR) -> Option<u32> {
    let handle = open_icon_key(key, KEY_READ).ok()?;
    let mut kind = REG_VALUE_TYPE::default();
    let mut data = 0u32;
    let mut size = 4u32;
    let status = unsafe {
        RegQueryValueExW(
            handle,
            name,
            None,
            Some(&mut kind),
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut size),
        )
    };
    close_key(handle);
    if status == ERROR_SUCCESS && kind == REG_DWORD {
        Some(data)
    } else {
        None
    }
}

fn read_sz(key: &str, name: PCWSTR) -> Option<String> {
    let handle = open_icon_key(key, KEY_READ).ok()?;
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let status = unsafe { RegQueryValueExW(handle, name, None, Some(&mut kind), None, Some(&mut size)) };
    if status != ERROR_SUCCESS || kind != REG_SZ || size < 2 {
        close_key(handle);
        return None;
    }
    let mut buffer = vec![0u16; (size as usize / 2) + 1];
    let status = unsafe {
        RegQueryValueExW(
            handle,
            name,
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
    };
    close_key(handle);
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = buffer.iter().position(|ch| *ch == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}

fn open_icon_key(key: &str, access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY, String> {
    let path = format!(r"Control Panel\NotifyIconSettings\{key}");
    let wide = wide(&path);
    open_wide(PCWSTR(wide.as_ptr()), access)
}

fn open_key(path: PCWSTR, access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY, String> {
    open_wide(path, access)
}

fn open_wide(path: PCWSTR, access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, 0, access, &mut key) };
    if status != ERROR_SUCCESS {
        Err("registry".into())
    } else {
        Ok(key)
    }
}

fn create_key(path: PCWSTR) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, path, &mut key) };
    if status != ERROR_SUCCESS {
        Err("registry".into())
    } else {
        Ok(key)
    }
}

fn close_key(key: HKEY) {
    unsafe {
        let _ = RegCloseKey(key);
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn RegEnumValue(
    key: HKEY,
    index: u32,
    name: &mut [u16],
    name_len: &mut u32,
    kind: &mut REG_VALUE_TYPE,
    data: &mut [u8],
    size: &mut u32,
) -> windows::Win32::Foundation::WIN32_ERROR {
    windows::Win32::System::Registry::RegEnumValueW(
        key,
        index,
        PWSTR(name.as_mut_ptr()),
        name_len,
        None,
        Some(&mut kind.0),
        Some(data.as_mut_ptr()),
        Some(size),
    )
}

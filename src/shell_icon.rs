use std::collections::HashMap;
use std::path::{Path, PathBuf};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    STGM_READ,
};
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::Shell::{
    IShellLinkW, SHGetFileInfoW, SHGetStockIconInfo, ShellLink, SHFILEINFOW, SHGFI_ICON,
    SHGFI_LARGEICON, SHGFI_SMALLICON, SHGSI_ICON, SHGSI_LARGEICON, SHGSI_SMALLICON, SHSTOCKICONINFO,
    SIID_DESKTOPPC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, DrawIconEx, LoadImageW, DI_NORMAL, HICON, IMAGE_ICON, LR_LOADFROMFILE,
};

pub const COMPUTER_ICON: &str = "shell:MyComputer";

pub struct IconCache {
    large: HashMap<PathBuf, HICON>,
    small: HashMap<PathBuf, HICON>,
}

impl IconCache {
    pub fn new() -> Self {
        Self {
            large: HashMap::new(),
            small: HashMap::new(),
        }
    }

    pub fn large(&mut self, path: &Path) -> HICON {
        if let Some(icon) = self.large.get(path) {
            return *icon;
        }
        let icon = load_icon(path, true);
        self.large.insert(path.to_path_buf(), icon);
        icon
    }

    pub fn small(&mut self, path: &Path) -> HICON {
        if let Some(icon) = self.small.get(path) {
            return *icon;
        }
        let icon = load_icon(path, false);
        self.small.insert(path.to_path_buf(), icon);
        icon
    }

    pub fn clear(&mut self) {
        for icon in self.large.values().chain(self.small.values()) {
            if !icon.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(*icon);
                }
            }
        }
        self.large.clear();
        self.small.clear();
    }
}

impl Drop for IconCache {
    fn drop(&mut self) {
        self.clear();
    }
}

pub unsafe fn draw_icon(hdc: windows::Win32::Graphics::Gdi::HDC, icon: HICON, x: i32, y: i32, size: i32) {
    if icon.is_invalid() {
        return;
    }
    let _ = DrawIconEx(hdc, x, y, icon, size, size, 0, None, DI_NORMAL);
}

fn load_icon(path: &Path, large: bool) -> HICON {
    let icon_path = shortcut_target(path)
        .or_else(|| url_icon(path))
        .unwrap_or_else(|| path.to_path_buf());
    let icon = load_icon_from_path(&icon_path, large);
    if !icon.is_invalid() {
        return icon;
    }
    if icon_path != path {
        return load_icon_from_path(path, large);
    }
    icon
}

fn load_icon_from_path(path: &Path, large: bool) -> HICON {
    if path == Path::new(COMPUTER_ICON) {
        return load_computer_icon(large);
    }
    if path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("ico"))
    {
        if let Some(icon) = load_ico(path, large) {
            return icon;
        }
    }
    let wide = to_wide(&path.to_string_lossy());
    let mut info = SHFILEINFOW::default();
    let flags = if large {
        SHGFI_ICON | SHGFI_LARGEICON
    } else {
        SHGFI_ICON | SHGFI_SMALLICON
    };
    unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        );
    }
    info.hIcon
}

fn load_computer_icon(large: bool) -> HICON {
    let mut info = SHSTOCKICONINFO {
        cbSize: std::mem::size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    let flags = if large {
        SHGSI_ICON | SHGSI_LARGEICON
    } else {
        SHGSI_ICON | SHGSI_SMALLICON
    };
    unsafe {
        if SHGetStockIconInfo(SIID_DESKTOPPC, flags, &mut info).is_ok() {
            return info.hIcon;
        }
    }
    HICON::default()
}

fn load_ico(path: &Path, large: bool) -> Option<HICON> {
    let wide = to_wide(&path.to_string_lossy());
    let size = if large { 32 } else { 16 };
    unsafe {
        let handle = LoadImageW(
            None,
            PCWSTR(wide.as_ptr()),
            IMAGE_ICON,
            size,
            size,
            LR_LOADFROMFILE,
        )
        .ok()?;
        Some(HICON(handle.0))
    }
}

fn shortcut_target(path: &Path) -> Option<PathBuf> {
    let extension = path.extension()?.to_str()?;
    if !extension.eq_ignore_ascii_case("lnk") {
        return None;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        let wide = to_wide(&path.to_string_lossy());
        persist.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let mut target = [0u16; 260];
        link.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
        let end = target.iter().position(|ch| *ch == 0).unwrap_or(target.len());
        if end == 0 {
            return None;
        }
        let resolved = PathBuf::from(String::from_utf16_lossy(&target[..end]));
        if resolved.exists() {
            Some(resolved)
        } else {
            None
        }
    }
}

fn url_icon(path: &Path) -> Option<PathBuf> {
    let extension = path.extension()?.to_str()?;
    if !extension.eq_ignore_ascii_case("url") {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let Some(value) = line.strip_prefix("IconFile=") else {
            continue;
        };
        let icon = PathBuf::from(value.trim());
        if icon.exists() {
            return Some(icon);
        }
    }
    None
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[allow(dead_code)]
fn unused_draw_struct(_: DRAWITEMSTRUCT) {}

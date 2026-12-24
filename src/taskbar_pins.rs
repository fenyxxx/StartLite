use std::env;
use std::path::{Path, PathBuf};

use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

#[derive(Clone)]
pub struct TaskbarPin {
    pub title: String,
    pub path: PathBuf,
    pub target: Option<PathBuf>,
}

pub struct TaskbarPins;

impl TaskbarPins {
    pub fn load() -> Vec<TaskbarPin> {
        let Some(appdata) = env::var_os("APPDATA") else {
            return Vec::new();
        };
        let folder = PathBuf::from(appdata)
            .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
        let Ok(read) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut pins = Vec::new();
        for item in read.flatten() {
            let path = item.path();
            if path.extension().and_then(|value| value.to_str()) != Some("lnk") {
                continue;
            }
            let title = path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("Программа")
                .to_string();
            let target = shortcut_target(&path);
            pins.push(TaskbarPin {
                title,
                path,
                target,
            });
        }
        pins.sort_by(|left, right| left.title.to_lowercase().cmp(&right.title.to_lowercase()));
        pins
    }
}

fn shortcut_target(path: &Path) -> Option<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        let wide: Vec<u16> = path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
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

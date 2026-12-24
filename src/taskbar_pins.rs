use std::env;
use std::path::{Path, PathBuf};

use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};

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

    pub fn pin(title: &str, target: &Path) -> Result<(), String> {
        let folder = pin_folder().ok_or("Не найдена папка закреплённых программ")?;
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        if Self::load()
            .iter()
            .any(|pin| pin_matches_path(pin, target))
        {
            return Ok(());
        }
        let file = folder.join(format!("{}.lnk", sanitize_title(title)));
        write_shortcut(&file, target)
    }

    pub fn unpin(target: &Path) -> Result<(), String> {
        for pin in Self::load() {
            if pin_matches_path(&pin, target) {
                std::fs::remove_file(&pin.path).map_err(|error| error.to_string())?;
            }
        }
        Ok(())
    }

    pub fn is_pinned(target: &Path) -> bool {
        Self::load().iter().any(|pin| pin_matches_path(pin, target))
    }

    pub fn resolve_target(path: &Path) -> PathBuf {
        shortcut_target(path).unwrap_or_else(|| path.to_path_buf())
    }
}

fn pin_folder() -> Option<PathBuf> {
    let appdata = env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"))
}

fn pin_matches_path(pin: &TaskbarPin, target: &Path) -> bool {
    pin.target
        .as_ref()
        .map(|path| path.to_string_lossy().eq_ignore_ascii_case(&target.to_string_lossy()))
        .unwrap_or(false)
        || pin
            .path
            .to_string_lossy()
            .eq_ignore_ascii_case(&target.to_string_lossy())
}

fn sanitize_title(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => ch,
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Программа".into()
    } else {
        trimmed.to_string()
    }
}

fn write_shortcut(link_path: &Path, target: &Path) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("Не удалось создать ярлык: {error}"))?;
        let target_wide: Vec<u16> = target
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        link.SetPath(PCWSTR(target_wide.as_ptr()))
            .map_err(|error| format!("Не удалось указать программу: {error}"))?;
        let persist: IPersistFile = link
            .cast()
            .map_err(|error| format!("Не удалось сохранить ярлык: {error}"))?;
        let link_wide: Vec<u16> = link_path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        persist
            .Save(PCWSTR(link_wide.as_ptr()), true)
            .map_err(|error| format!("Не удалось записать ярлык: {error}"))?;
    }
    Ok(())
}

fn explorer_fallback(path: &Path) -> Option<PathBuf> {
    let title = path.file_stem().and_then(|value| value.to_str()).unwrap_or("");
    if !title.eq_ignore_ascii_case("File Explorer") {
        return None;
    }
    let windir = env::var_os("WINDIR")?;
    let explorer = PathBuf::from(windir).join("explorer.exe");
    explorer.exists().then_some(explorer)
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
        if link.GetPath(&mut target, std::ptr::null_mut(), 0).is_err()
            || target.first().copied().unwrap_or(0) == 0
        {
            target = [0u16; 260];
            let _ = link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32);
        }
        let end = target.iter().position(|ch| *ch == 0).unwrap_or(target.len());
        if end == 0 {
            return explorer_fallback(path);
        }
        let resolved = PathBuf::from(String::from_utf16_lossy(&target[..end]));
        if resolved.exists() {
            Some(resolved)
        } else {
            explorer_fallback(path)
        }
    }
}

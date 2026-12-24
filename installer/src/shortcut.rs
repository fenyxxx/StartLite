use std::path::Path;

use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

pub struct Shortcut;

impl Shortcut {
    pub fn create(link_path: &Path, target: &Path, work_dir: &Path) -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| format!("Не удалось создать ярлык: {error}"))?;
            let target_wide = to_wide(&target.to_string_lossy());
            let work_wide = to_wide(&work_dir.to_string_lossy());
            link.SetPath(PCWSTR(target_wide.as_ptr()))
                .map_err(|error| format!("Не удалось указать путь ярлыка: {error}"))?;
            link.SetWorkingDirectory(PCWSTR(work_wide.as_ptr()))
                .map_err(|error| format!("Не удалось указать папку ярлыка: {error}"))?;
            let file: IPersistFile = link
                .cast()
                .map_err(|error| format!("Не удалось сохранить ярлык: {error}"))?;
            let link_wide = to_wide(&link_path.to_string_lossy());
            file.Save(PCWSTR(link_wide.as_ptr()), true)
                .map_err(|error| format!("Не удалось записать ярлык: {error}"))?;
        }
        Ok(())
    }

    pub fn remove(link_path: &Path) -> Result<(), String> {
        if link_path.exists() {
            std::fs::remove_file(link_path)
                .map_err(|error| format!("Не удалось удалить ярлык: {error}"))?;
        }
        Ok(())
    }
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

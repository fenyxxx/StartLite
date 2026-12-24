use std::env;
use std::path::PathBuf;

pub struct Paths;

impl Paths {
    pub fn install_dir() -> Result<PathBuf, String> {
        let local = env::var_os("LOCALAPPDATA").ok_or("Не найдена папка LOCALAPPDATA")?;
        Ok(PathBuf::from(local).join("StartLite"))
    }

    pub fn app_exe() -> Result<PathBuf, String> {
        Ok(Self::install_dir()?.join("startlite.exe"))
    }

    pub fn setup_exe() -> Result<PathBuf, String> {
        Ok(Self::install_dir()?.join("StartLite-Setup.exe"))
    }

    pub fn start_menu_shortcut() -> Result<PathBuf, String> {
        let appdata = env::var_os("APPDATA").ok_or("Не найдена папка APPDATA")?;
        Ok(PathBuf::from(appdata)
            .join(r"Microsoft\Windows\Start Menu\Programs\StartLite.lnk"))
    }

    pub fn current_exe() -> Result<PathBuf, String> {
        env::current_exe().map_err(|error| error.to_string())
    }
}

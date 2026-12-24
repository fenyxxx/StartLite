use std::fs;
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::paths::Paths;
use crate::registry_store::RegistryStore;
use crate::shell_restore::ShellRestore;
use crate::shortcut::Shortcut;

pub struct Uninstaller;

impl Uninstaller {
    pub fn relaunch_from_temp(silent: bool) -> Result<bool, String> {
        let current = Paths::current_exe()?;
        let install_dir = Paths::install_dir()?;
        if !current.starts_with(&install_dir) {
            return Ok(false);
        }
        let temp = std::env::temp_dir().join("StartLite-Setup-uninstall.exe");
        fs::copy(&current, &temp)
            .map_err(|error| format!("Не удалось подготовить удаление: {error}"))?;
        let mut command = Command::new(&temp);
        command.arg("/uninstall").arg("/fromtemp");
        if silent {
            command.arg("/silent");
        }
        command
            .spawn()
            .map_err(|error| format!("Не удалось запустить удаление: {error}"))?;
        Ok(true)
    }

    pub fn uninstall() -> Result<(), String> {
        stop_running();
        ShellRestore::restore();
        RegistryStore::remove_autostart()?;
        RegistryStore::remove_app_key()?;
        RegistryStore::remove_uninstall()?;
        Shortcut::remove(&Paths::start_menu_shortcut()?)?;

        let install_dir = Paths::install_dir()?;
        if install_dir.exists() {
            remove_dir_with_retry(&install_dir)?;
        }
        ShellRestore::restore();
        schedule_temp_cleanup();
        Ok(())
    }
}

fn stop_running() {
    let _ = Command::new("taskkill")
        .args(["/IM", "startlite.exe", "/F"])
        .output();
    thread::sleep(Duration::from_millis(400));
}

fn remove_dir_with_retry(path: &std::path::Path) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..8 {
        match fs::remove_dir_all(path) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last = error.to_string();
                thread::sleep(Duration::from_millis(250));
            }
        }
    }
    Err(format!("Не удалось удалить {}: {last}", path.display()))
}

fn schedule_temp_cleanup() {
    let Ok(current) = Paths::current_exe() else {
        return;
    };
    let temp = std::env::temp_dir().join("StartLite-Setup-uninstall.exe");
    if current != temp {
        return;
    }
    let command = format!(
        "ping 127.0.0.1 -n 3 >nul & del /f /q \"{}\"",
        temp.display()
    );
    let _ = Command::new("cmd").args(["/C", &command]).spawn();
}

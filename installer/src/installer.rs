use std::fs;
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::paths::Paths;
use crate::registry_store::RegistryStore;
use crate::shell_restore::ShellRestore;
use crate::shortcut::Shortcut;

const APP_BYTES: &[u8] = include_bytes!("../../target/release/startlite.exe");

pub struct Installer;

impl Installer {
    pub fn install() -> Result<(), String> {
        let install_dir = Paths::install_dir()?;
        let app_exe = Paths::app_exe()?;
        let setup_exe = Paths::setup_exe()?;
        let current = Paths::current_exe()?;

        stop_running();
        ShellRestore::restore();

        fs::create_dir_all(&install_dir)
            .map_err(|error| format!("Не удалось создать папку установки: {error}"))?;
        write_with_retry(&app_exe, APP_BYTES)?;
        if current != setup_exe {
            fs::copy(&current, &setup_exe)
                .map_err(|error| format!("Не удалось сохранить установщик: {error}"))?;
        }

        Shortcut::create(&Paths::start_menu_shortcut()?, &app_exe, &install_dir)?;
        RegistryStore::write_uninstall(
            &install_dir.to_string_lossy(),
            &setup_exe.to_string_lossy(),
            &app_exe.to_string_lossy(),
        )?;

        Command::new(&app_exe)
            .spawn()
            .map_err(|error| format!("Не удалось запустить StartLite: {error}"))?;
        Ok(())
    }
}

fn stop_running() {
    let _ = Command::new("taskkill")
        .args(["/IM", "startlite.exe", "/F"])
        .output();
    thread::sleep(Duration::from_millis(400));
}

fn write_with_retry(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..8 {
        match fs::write(path, bytes) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last = error.to_string();
                thread::sleep(Duration::from_millis(250));
            }
        }
    }
    Err(format!("Не удалось записать {}: {last}", path.display()))
}

use std::env;
use std::path::{Path, PathBuf};

use windows::core::PWSTR;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    SHGetKnownFolderPath, FOLDERID_ComputerFolder, FOLDERID_ControlPanelFolder, FOLDERID_Documents,
    FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, KF_FLAG_DEFAULT,
};

use crate::program_catalog::{ProgramCatalog, ProgramEntry};

#[derive(Clone)]
pub struct MenuProgram {
    pub title: String,
    pub path: PathBuf,
}

#[derive(Clone)]
pub struct MenuPlace {
    pub title: String,
    pub path: PathBuf,
}

pub struct StartMenuModel {
    pub user_name: String,
    pub left_programs: Vec<MenuProgram>,
    pub places: Vec<MenuPlace>,
    pub catalog: ProgramCatalog,
}

impl StartMenuModel {
    pub fn load() -> Self {
        let catalog = ProgramCatalog::load();
        Self {
            user_name: env::var("USERNAME").unwrap_or_else(|_| "Пользователь".into()),
            left_programs: load_left_programs(&catalog),
            places: load_places(),
            catalog,
        }
    }

    pub fn search(&self, query: &str) -> Vec<MenuProgram> {
        self.catalog
            .search(query)
            .into_iter()
            .map(|entry| MenuProgram {
                title: entry.name,
                path: entry.path,
            })
            .collect()
    }
}

fn load_left_programs(catalog: &ProgramCatalog) -> Vec<MenuProgram> {
    let mut items = Vec::new();
    let mut seen = Vec::new();

    if let Some(appdata) = env::var_os("APPDATA") {
        let pinned = PathBuf::from(appdata)
            .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\StartMenu");
        if let Ok(read) = std::fs::read_dir(pinned) {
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
                push_unique(&mut items, &mut seen, title, path);
            }
        }
    }

    for (title, path) in system_programs() {
        if path.exists() {
            push_unique(&mut items, &mut seen, title, path);
        }
    }

    let _ = catalog;
    items
}

fn system_programs() -> Vec<(String, PathBuf)> {
    let windir = env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let windir = PathBuf::from(windir);
    let mut items = vec![
        ("Блокнот".into(), windir.join(r"System32\notepad.exe")),
        ("Калькулятор".into(), windir.join(r"System32\calc.exe")),
        ("Командная строка".into(), windir.join(r"System32\cmd.exe")),
        ("Проводник".into(), windir.join("explorer.exe")),
        ("Paint".into(), windir.join(r"System32\mspaint.exe")),
    ];
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        items.push((
            "Paint".into(),
            PathBuf::from(local).join(r"Microsoft\WindowsApps\mspaint.exe"),
        ));
    }
    items
}

fn load_places() -> Vec<MenuPlace> {
    let mut places = Vec::new();
    push_place(
        &mut places,
        "Мой компьютер",
        known_folder(&FOLDERID_ComputerFolder).or_else(|| {
            env::var_os("WINDIR").map(|windir| PathBuf::from(windir).join("explorer.exe"))
        }),
    );
    push_place(&mut places, "Документы", known_folder(&FOLDERID_Documents));
    push_place(&mut places, "Изображения", known_folder(&FOLDERID_Pictures));
    push_place(&mut places, "Музыка", known_folder(&FOLDERID_Music));
    push_place(&mut places, "Загрузки", known_folder(&FOLDERID_Downloads));
    push_place(
        &mut places,
        "Панель управления",
        known_folder(&FOLDERID_ControlPanelFolder).or_else(|| {
            env::var_os("WINDIR").map(|windir| PathBuf::from(windir).join(r"System32\control.exe"))
        }),
    );
    if let Some(windir) = env::var_os("WINDIR") {
        places.push(MenuPlace {
            title: "Выполнить...".into(),
            path: PathBuf::from(windir).join(r"System32\rundll32.exe"),
        });
    }
    places
}

fn push_place(places: &mut Vec<MenuPlace>, title: &str, path: Option<PathBuf>) {
    if let Some(path) = path {
        places.push(MenuPlace {
            title: title.to_string(),
            path,
        });
    }
}

fn push_unique(items: &mut Vec<MenuProgram>, seen: &mut Vec<String>, title: String, path: PathBuf) {
    let key = title.to_lowercase();
    if seen.iter().any(|value| value == &key) {
        return;
    }
    seen.push(key);
    items.push(MenuProgram { title, path });
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let result = pwstr_to_path(path);
        CoTaskMemFree(Some(path.0 as *const _));
        result
    }
}

fn pwstr_to_path(value: PWSTR) -> Option<PathBuf> {
    if value.is_null() {
        return None;
    }
    unsafe {
        let text = value.to_string().ok()?;
        if text.is_empty() {
            None
        } else {
            Some(PathBuf::from(text))
        }
    }
}

#[allow(dead_code)]
fn path_exists(path: &Path) -> bool {
    path.exists()
}

#[allow(dead_code)]
fn unused_entry(_: &ProgramEntry) {}

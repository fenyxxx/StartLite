use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ProgramEntry {
    pub name: String,
    pub path: PathBuf,
}

pub struct ProgramCatalog {
    entries: Vec<ProgramEntry>,
}

impl ProgramCatalog {
    pub fn load() -> Self {
        let mut entries = Vec::new();
        let mut seen_names = HashSet::new();

        for root in start_menu_roots() {
            collect_entries(&root, &mut entries, &mut seen_names);
        }

        entries.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
        Self { entries }
    }

    pub fn entries(&self) -> &[ProgramEntry] {
        &self.entries
    }

    pub fn search(&self, query: &str) -> Vec<ProgramEntry> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return self.entries.clone();
        }

        let mut starts = Vec::new();
        let mut contains = Vec::new();
        for entry in &self.entries {
            let name = entry.name.to_lowercase();
            if name.starts_with(&needle) {
                starts.push(entry.clone());
            } else if name.contains(&needle) {
                contains.push(entry.clone());
            }
        }
        starts.extend(contains);
        starts
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

fn start_menu_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(appdata) = env::var_os("APPDATA") {
        roots.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu"));
    }
    if let Some(program_data) = env::var_os("ProgramData") {
        roots.push(PathBuf::from(program_data).join(r"Microsoft\Windows\Start Menu"));
    }
    roots
}

fn collect_entries(root: &Path, entries: &mut Vec<ProgramEntry>, seen_names: &mut HashSet<String>) {
    let Ok(walker) = walk_dir(root) else {
        return;
    };

    for path in walker {
        if !is_launchable(&path) {
            continue;
        }
        if is_in_startup(&path) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|value| value.to_str()) else {
            continue;
        };
        let name = stem.trim();
        if name.is_empty() || is_uninstaller(name) {
            continue;
        }
        let key = name.to_lowercase();
        if !seen_names.insert(key) {
            continue;
        }
        entries.push(ProgramEntry {
            name: name.to_string(),
            path,
        });
    }
}

fn walk_dir(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let read = match fs::read_dir(&dir) {
            Ok(read) => read,
            Err(_) => continue,
        };
        for item in read.flatten() {
            let path = item.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                files.push(path);
            }
        }
    }
    Ok(files)
}

fn is_launchable(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .as_deref(),
        Some("lnk" | "url" | "exe" | "appref-ms" | "msc")
    )
}

fn is_in_startup(path: &Path) -> bool {
    path.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .map(|value| value.eq_ignore_ascii_case("Startup"))
            .unwrap_or(false)
    })
}

fn is_uninstaller(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("uninstall")
        || lower.contains("удалить")
        || lower.contains("деинсталл")
        || lower.contains("деинстал")
        || lower.starts_with("unins")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_prefers_prefix_matches() {
        let catalog = ProgramCatalog {
            entries: vec![
                ProgramEntry {
                    name: "Calculator".into(),
                    path: PathBuf::from("calc.lnk"),
                },
                ProgramEntry {
                    name: "Notepad".into(),
                    path: PathBuf::from("notepad.lnk"),
                },
                ProgramEntry {
                    name: "Calc Tools".into(),
                    path: PathBuf::from("tools.lnk"),
                },
            ],
        };

        let found = catalog.search("calc");
        assert_eq!(found[0].name, "Calculator");
        assert_eq!(found[1].name, "Calc Tools");
    }

    #[test]
    fn load_reads_installed_start_menu_programs() {
        let catalog = ProgramCatalog::load();
        assert!(catalog.len() > 0, "меню Пуск должно содержать хотя бы одну программу");
    }
}

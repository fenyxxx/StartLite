use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct FileHit {
    pub title: String,
    pub path: PathBuf,
}

pub struct FileSearch {
    files: Vec<FileHit>,
}

impl FileSearch {
    pub fn load() -> Self {
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        if let Some(appdata) = env::var_os("APPDATA") {
            collect_recent(
                &PathBuf::from(appdata).join(r"Microsoft\Windows\Recent"),
                &mut files,
                &mut seen,
            );
        }
        if let Some(profile) = env::var_os("USERPROFILE") {
            let profile = PathBuf::from(profile);
            for name in ["Desktop", "Documents", "Downloads", "Pictures"] {
                collect_files(&profile.join(name), 0, &mut files, &mut seen);
            }
        }
        Self { files }
    }

    pub fn search(&self, query: &str) -> Vec<FileHit> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut starts = Vec::new();
        let mut contains = Vec::new();
        for file in &self.files {
            let name = file.title.to_lowercase();
            if name.starts_with(&needle) {
                starts.push(file.clone());
            } else if name.contains(&needle) {
                contains.push(file.clone());
            }
            if starts.len() + contains.len() >= 40 {
                break;
            }
        }
        starts.extend(contains);
        starts.truncate(30);
        starts
    }
}

fn collect_recent(folder: &Path, files: &mut Vec<FileHit>, seen: &mut HashSet<String>) {
    let Ok(read) = std::fs::read_dir(folder) else {
        return;
    };
    for item in read.flatten() {
        let path = item.path();
        let title = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("Файл")
            .to_string();
        push_file(files, seen, title, path);
        if files.len() >= 400 {
            return;
        }
    }
}

fn collect_files(folder: &Path, depth: u32, files: &mut Vec<FileHit>, seen: &mut HashSet<String>) {
    if depth > 2 || files.len() >= 800 {
        return;
    }
    let Ok(read) = std::fs::read_dir(folder) else {
        return;
    };
    for item in read.flatten() {
        let path = item.path();
        if path.is_dir() {
            collect_files(&path, depth + 1, files, seen);
            continue;
        }
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        push_file(files, seen, name.to_string(), path);
        if files.len() >= 800 {
            return;
        }
    }
}

fn push_file(files: &mut Vec<FileHit>, seen: &mut HashSet<String>, title: String, path: PathBuf) {
    let key = path.to_string_lossy().to_lowercase();
    if seen.insert(key) {
        files.push(FileHit { title, path });
    }
}

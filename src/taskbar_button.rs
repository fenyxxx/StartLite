use std::path::PathBuf;

use windows::Win32::Foundation::HWND;

#[derive(Clone)]
pub struct TaskbarButton {
    pub title: String,
    pub path: PathBuf,
    pub hwnd: Option<HWND>,
}

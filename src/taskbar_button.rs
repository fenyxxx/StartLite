use std::path::PathBuf;

use windows::Win32::Foundation::HWND;

use crate::button_window::ButtonWindow;

#[derive(Clone)]
pub struct TaskbarButton {
    pub title: String,
    pub path: PathBuf,
    pub target: PathBuf,
    pub hwnd: Option<HWND>,
    pub pinned: bool,
    pub windows: Vec<ButtonWindow>,
}

use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow, TrackPopupMenu,
    MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
};

use crate::taskbar_button::TaskbarButton;

const CMD_CLOSE: usize = 3101;
const CMD_PIN: usize = 3102;
const CMD_UNPIN: usize = 3103;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonCommand {
    None,
    Close,
    Pin,
    Unpin,
}

pub struct TaskbarButtonMenu;

impl TaskbarButtonMenu {
    pub fn show(owner: HWND, button: &TaskbarButton) -> ButtonCommand {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return ButtonCommand::None;
            };
            if !button.windows.is_empty() {
                let label = if button.windows.len() > 1 {
                    w!("Закрыть все окна")
                } else {
                    w!("Закрыть окно")
                };
                let _ = AppendMenuW(menu, MF_STRING, CMD_CLOSE, label);
            }
            if button.pinned {
                let _ = AppendMenuW(menu, MF_STRING, CMD_UNPIN, w!("Открепить от панели задач"));
            } else {
                let _ = AppendMenuW(menu, MF_STRING, CMD_PIN, w!("Закрепить на панели задач"));
            }
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            let _ = SetForegroundWindow(owner);
            let command = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
                point.x,
                point.y,
                0,
                owner,
                None,
            );
            let _ = DestroyMenu(menu);
            match command.0 as usize {
                CMD_CLOSE => ButtonCommand::Close,
                CMD_PIN => ButtonCommand::Pin,
                CMD_UNPIN => ButtonCommand::Unpin,
                _ => ButtonCommand::None,
            }
        }
    }
}

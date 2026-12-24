use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow, TrackPopupMenu,
    MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
};

const CMD_PIN: usize = 3201;
const CMD_UNPIN: usize = 3202;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ItemCommand {
    None,
    Pin,
    Unpin,
}

pub struct StartMenuItemMenu;

impl StartMenuItemMenu {
    pub fn show(owner: HWND, pinned: bool) -> ItemCommand {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return ItemCommand::None;
            };
            if pinned {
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
                CMD_PIN => ItemCommand::Pin,
                CMD_UNPIN => ItemCommand::Unpin,
                _ => ItemCommand::None,
            }
        }
    }
}

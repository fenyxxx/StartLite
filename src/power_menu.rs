use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, SetForegroundWindow, TrackPopupMenu, MF_SEPARATOR,
    MF_STRING, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON,
};

use crate::power_action::PowerAction;

const CMD_LOCK: usize = 4101;
const CMD_SLEEP: usize = 4102;
const CMD_HIBERNATE: usize = 4103;
const CMD_RESTART: usize = 4104;
const CMD_SHUTDOWN: usize = 4105;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PowerCommand {
    None,
    Lock,
    Sleep,
    Hibernate,
    Restart,
    ShutDown,
}

pub struct PowerMenu;

impl PowerMenu {
    pub fn show(owner: HWND, x: i32, y: i32) -> PowerCommand {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return PowerCommand::None;
            };
            let _ = AppendMenuW(menu, MF_STRING, CMD_LOCK, w!("Блокировка"));
            let _ = AppendMenuW(menu, MF_STRING, CMD_SLEEP, w!("Сон"));
            if PowerAction::hibernate_allowed() {
                let _ = AppendMenuW(menu, MF_STRING, CMD_HIBERNATE, w!("Гибернация"));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, CMD_RESTART, w!("Перезагрузка"));
            let _ = AppendMenuW(menu, MF_STRING, CMD_SHUTDOWN, w!("Выключение"));
            let _ = SetForegroundWindow(owner);
            let command = TrackPopupMenu(
                menu,
                TPM_RIGHTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
                x,
                y,
                0,
                owner,
                None,
            );
            let _ = DestroyMenu(menu);
            match command.0 as usize {
                CMD_LOCK => PowerCommand::Lock,
                CMD_SLEEP => PowerCommand::Sleep,
                CMD_HIBERNATE => PowerCommand::Hibernate,
                CMD_RESTART => PowerCommand::Restart,
                CMD_SHUTDOWN => PowerCommand::ShutDown,
                _ => PowerCommand::None,
            }
        }
    }
}

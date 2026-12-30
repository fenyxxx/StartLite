use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, LUID};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::{
    ExitWindowsEx, LockWorkStation, EWX_LOGOFF, EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN,
    SHUTDOWN_REASON,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONQUESTION, MB_YESNO,
};

pub struct PowerAction;

impl PowerAction {
    pub fn log_off() {
        unsafe {
            let _ = ExitWindowsEx(EWX_LOGOFF, SHUTDOWN_REASON(0));
        }
    }

    pub fn shut_down() {
        if !confirm(w!("Выключить компьютер?")) {
            return;
        }
        enable_shutdown_privilege();
        unsafe {
            let _ = ExitWindowsEx(EWX_SHUTDOWN | EWX_POWEROFF, SHUTDOWN_REASON(0));
        }
    }

    pub fn restart() {
        if !confirm(w!("Перезагрузить компьютер?")) {
            return;
        }
        enable_shutdown_privilege();
        unsafe {
            let _ = ExitWindowsEx(EWX_REBOOT, SHUTDOWN_REASON(0));
        }
    }

    pub fn sleep() {
        enable_shutdown_privilege();
        unsafe {
            let _ = SetSuspendState(false, false, false);
        }
    }

    pub fn hibernate() {
        enable_shutdown_privilege();
        unsafe {
            let _ = SetSuspendState(true, false, false);
        }
    }

    pub fn lock() {
        unsafe {
            let _ = LockWorkStation();
        }
    }

    pub fn hibernate_allowed() -> bool {
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SYSTEM\\CurrentControlSet\\Control\\Power"),
                w!("HibernateEnabled"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut data as *mut u32 as *mut _),
                Some(&mut size),
            )
        };
        status == ERROR_SUCCESS && data != 0
    }
}

fn confirm(text: windows::core::PCWSTR) -> bool {
    let answer = unsafe { MessageBoxW(None, text, w!("StartLite"), MB_YESNO | MB_ICONQUESTION) };
    answer == IDYES
}

fn enable_shutdown_privilege() {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .is_err()
        {
            return;
        }

        let mut luid = LUID::default();
        if LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut luid).is_ok() {
            let privileges = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [windows::Win32::Security::LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            let _ = AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None);
        }
        let _ = CloseHandle(token);
    }
}

use windows::core::w;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
};

#[derive(Clone, Copy)]
pub struct MenuTheme {
    pub background: u32,
    pub left: u32,
    pub right: u32,
    pub text: u32,
    pub muted: u32,
    pub hover: u32,
    pub hover_text: u32,
    pub border: u32,
    pub search_bg: u32,
    pub header: u32,
}

impl MenuTheme {
    pub fn system() -> Self {
        if apps_use_light_theme() {
            Self::light()
        } else {
            Self::dark()
        }
    }

    fn light() -> Self {
        Self {
            background: rgb(243, 243, 243),
            left: rgb(249, 249, 249),
            right: rgb(235, 235, 235),
            text: rgb(27, 27, 27),
            muted: rgb(90, 90, 90),
            hover: rgb(214, 232, 250),
            hover_text: rgb(20, 20, 20),
            border: rgb(190, 190, 190),
            search_bg: rgb(255, 255, 255),
            header: rgb(243, 243, 243),
        }
    }

    fn dark() -> Self {
        Self {
            background: rgb(32, 32, 32),
            left: rgb(43, 43, 43),
            right: rgb(37, 37, 37),
            text: rgb(240, 240, 240),
            muted: rgb(180, 180, 180),
            hover: rgb(62, 62, 62),
            hover_text: rgb(255, 255, 255),
            border: rgb(70, 70, 70),
            search_bg: rgb(28, 28, 28),
            header: rgb(32, 32, 32),
        }
    }
}

fn apps_use_light_theme() -> bool {
    let mut data = 1u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && data != 0
}

fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

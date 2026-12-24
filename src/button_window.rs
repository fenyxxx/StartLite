use windows::Win32::Foundation::HWND;

#[derive(Clone)]
pub struct ButtonWindow {
    pub hwnd: HWND,
    pub title: String,
}

use windows::core::w;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetPixel,
    ReleaseDC, SelectObject, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetForegroundWindow, GetSystemMetrics, GetWindowRect, SM_CXSCREEN,
    SM_CYSCREEN,
};

pub struct TrayColor {
    current: u32,
}

impl TrayColor {
    pub fn new(initial: u32) -> Self {
        Self { current: initial }
    }

    pub fn current(&self) -> u32 {
        self.current
    }

    pub fn adopt(&mut self, sampled: Option<u32>) -> bool {
        let Some(sampled) = sampled else {
            return false;
        };
        if !Self::usable(sampled) || sampled == self.current {
            return false;
        }
        self.current = sampled;
        true
    }

    pub fn usable(color: u32) -> bool {
        let red = color & 0xFF;
        let green = (color >> 8) & 0xFF;
        let blue = (color >> 16) & 0xFF;
        red.max(green).max(blue) >= 16
    }

    pub fn current_usable(&self) -> bool {
        Self::usable(self.current)
    }

    pub fn sample() -> Option<u32> {
        unsafe {
            let shell = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
            let tray = FindWindowExW(shell, None, w!("TrayNotifyWnd"), None).ok()?;
            let mut rect = RECT::default();
            GetWindowRect(tray, &mut rect).ok()?;
            let width = (rect.right - rect.left).max(1);
            let height = (rect.bottom - rect.top).max(1);
            let hdc = GetDC(None);
            if hdc.0.is_null() {
                return None;
            }
            let memory = CreateCompatibleDC(hdc);
            let bitmap = CreateCompatibleBitmap(hdc, width, height);
            if memory.0.is_null() || bitmap.0.is_null() {
                if !bitmap.0.is_null() {
                    let _ = DeleteObject(bitmap);
                }
                if !memory.0.is_null() {
                    let _ = DeleteDC(memory);
                }
                let _ = ReleaseDC(None, hdc);
                return None;
            }
            let old = SelectObject(memory, bitmap);
            let copied = BitBlt(memory, 0, 0, width, height, hdc, rect.left, rect.top, SRCCOPY).is_ok();
            let mut pixels = Vec::new();
            if copied {
                for step in 1..=7 {
                    let x = width * step / 8;
                    let pixel = GetPixel(memory, x, height / 2);
                    if pixel.0 != 0xFFFF_FFFF {
                        pixels.push(pixel.0);
                    }
                    let top = GetPixel(memory, x, 3.min(height - 1));
                    if top.0 != 0xFFFF_FFFF {
                        pixels.push(top.0);
                    }
                }
            }
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(memory);
            let _ = ReleaseDC(None, hdc);
            median_color(&pixels).filter(|color| Self::usable(*color))
        }
    }

    pub fn screen_covered() -> bool {
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground.0.is_null() {
                return false;
            }
            let mut rect = RECT::default();
            if GetWindowRect(foreground, &mut rect).is_err() {
                return false;
            }
            let width = GetSystemMetrics(SM_CXSCREEN);
            let height = GetSystemMetrics(SM_CYSCREEN);
            rect.left <= 0 && rect.top <= 0 && rect.right >= width && rect.bottom >= height
        }
    }
}

fn median_color(pixels: &[u32]) -> Option<u32> {
    if pixels.is_empty() {
        return None;
    }
    let mut red: Vec<u32> = pixels.iter().map(|pixel| pixel & 0xFF).collect();
    let mut green: Vec<u32> = pixels.iter().map(|pixel| (pixel >> 8) & 0xFF).collect();
    let mut blue: Vec<u32> = pixels.iter().map(|pixel| (pixel >> 16) & 0xFF).collect();
    red.sort_unstable();
    green.sort_unstable();
    blue.sort_unstable();
    let mid = pixels.len() / 2;
    Some(red[mid] | (green[mid] << 8) | (blue[mid] << 16))
}

#[cfg(test)]
mod tests {
    use super::TrayColor;

    #[test]
    fn adopt_takes_the_sampled_tray_color() {
        let mut color = TrayColor::new(0x00F3F3F3);
        assert!(color.adopt(Some(0x00F3DED5)));
        assert_eq!(color.current(), 0x00F3DED5);
        assert!(!color.adopt(Some(0x00F3DED5)));
    }

    #[test]
    fn black_login_sample_is_rejected() {
        let mut color = TrayColor::new(0x00F3F3F3);
        assert!(!TrayColor::usable(0));
        assert!(!color.adopt(Some(0)));
        assert_eq!(color.current(), 0x00F3F3F3);
        assert!(TrayColor::usable(0x00F3F3F3));
    }
}

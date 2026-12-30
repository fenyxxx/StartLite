use windows::core::w;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
    SM_CXSCREEN, SM_CYSCREEN,
};

const CLOSE_DELTA: i32 = 14;
const STABLE_HITS: u8 = 4;

pub struct TrayColor {
    current: u32,
    pending: Option<u32>,
    pending_hits: u8,
}

impl TrayColor {
    pub fn new(initial: u32) -> Self {
        Self {
            current: initial,
            pending: None,
            pending_hits: 0,
        }
    }

    pub fn current(&self) -> u32 {
        self.current
    }

    pub fn observe(&mut self, sampled: Option<u32>, cursor_on_bar: bool) -> bool {
        if cursor_on_bar {
            self.pending = None;
            self.pending_hits = 0;
            return false;
        }
        let Some(sampled) = sampled else {
            return false;
        };
        if channel_delta(sampled, self.current) <= CLOSE_DELTA {
            self.pending = None;
            self.pending_hits = 0;
            if sampled == self.current {
                return false;
            }
            self.current = sampled;
            return true;
        }
        let same_pending = self
            .pending
            .map(|pending| channel_delta(sampled, pending) <= CLOSE_DELTA)
            .unwrap_or(false);
        if same_pending {
            self.pending_hits = self.pending_hits.saturating_add(1);
        } else {
            self.pending = Some(sampled);
            self.pending_hits = 1;
        }
        if self.pending_hits < STABLE_HITS {
            return false;
        }
        self.current = sampled;
        self.pending = None;
        self.pending_hits = 0;
        true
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
            let mut pixels = Vec::new();
            for step in 1..=7 {
                let x = rect.left + width * step / 8;
                let y = rect.top + height / 2;
                let pixel = GetPixel(hdc, x, y);
                if pixel.0 != 0xFFFF_FFFF {
                    pixels.push(pixel.0);
                }
                let top = GetPixel(hdc, x, rect.top + 3);
                if top.0 != 0xFFFF_FFFF {
                    pixels.push(top.0);
                }
            }
            let _ = ReleaseDC(None, hdc);
            median_color(&pixels)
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

    pub fn cursor_on_bar(top: i32, height: i32) -> bool {
        unsafe {
            let mut point = POINT::default();
            if GetCursorPos(&mut point).is_err() {
                return false;
            }
            point.y >= top && point.y <= top + height.max(1)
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

fn channel_delta(left: u32, right: u32) -> i32 {
    let channels = |color: u32| {
        [
            (color & 0xFF) as i32,
            ((color >> 8) & 0xFF) as i32,
            ((color >> 16) & 0xFF) as i32,
        ]
    };
    let left = channels(left);
    let right = channels(right);
    (left[0] - right[0])
        .abs()
        .max((left[1] - right[1]).abs())
        .max((left[2] - right[2]).abs())
}

#[cfg(test)]
mod tests {
    use super::TrayColor;

    #[test]
    fn hover_sample_does_not_change_color() {
        let mut color = TrayColor::new(0x00F3DED5);
        assert!(!color.observe(Some(0x00F9EFEA), true));
        assert_eq!(color.current(), 0x00F3DED5);
    }

    #[test]
    fn held_color_ignores_a_capture_overlay_sample() {
        let mut color = TrayColor::new(0x00F3DED5);
        assert!(!color.observe(Some(0x00E6E6E6), true));
        assert_eq!(color.current(), 0x00F3DED5);
    }

    #[test]
    fn large_jump_waits_until_the_sample_stays() {
        let mut color = TrayColor::new(0x00F3DED5);
        let dark = 0x00635E5A;
        assert!(!color.observe(Some(dark), false));
        assert!(!color.observe(Some(dark), false));
        assert!(!color.observe(Some(dark), false));
        assert!(color.observe(Some(dark), false));
        assert_eq!(color.current(), dark);
    }
}

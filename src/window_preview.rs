use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, GetWindowRect, SM_CXSCREEN};

use crate::button_window::ButtonWindow;
use crate::preview_card::PreviewCard;

pub struct WindowPreview {
    cards: Vec<PreviewCard>,
}

impl WindowPreview {
    pub fn new() -> Self {
        Self { cards: Vec::new() }
    }

    pub fn show(
        &mut self,
        owner: HWND,
        anchor_x: i32,
        taskbar_top: i32,
        windows: &[ButtonWindow],
        scale: f32,
    ) {
        self.hide();
        if windows.len() < 2 {
            return;
        }
        let screen = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
        let gap = px(8, scale);
        let margin = px(8, scale);
        let mut width = px(220, scale);
        let height = px(148, scale);
        let count = windows.len() as i32;
        let available = screen - margin * 2 - gap * (count - 1);
        if count * width > available {
            width = (available / count).max(px(140, scale));
        }
        let total = count * width + (count - 1) * gap;
        let mut left = anchor_x - total / 2;
        if left < margin {
            left = margin;
        }
        if left + total > screen - margin {
            left = (screen - margin - total).max(margin);
        }
        let top = (taskbar_top - height - px(8, scale)).max(0);
        for (index, window) in windows.iter().enumerate() {
            let x = left + index as i32 * (width + gap);
            if let Some(card) = PreviewCard::open(owner, window, x, top, width, height, scale) {
                self.cards.push(card);
            }
        }
    }

    pub fn hide(&mut self) {
        self.cards.clear();
    }

    pub fn is_visible(&self) -> bool {
        !self.cards.is_empty()
    }

    pub fn contains_cursor(&self) -> bool {
        let mut point = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut point);
        }
        self.cards.iter().any(|card| {
            let mut rect = RECT::default();
            unsafe {
                let _ = GetWindowRect(card.hwnd(), &mut rect);
            }
            point.x >= rect.left - 6
                && point.x <= rect.right + 6
                && point.y >= rect.top - 6
                && point.y <= rect.bottom + 12
        })
    }
}

fn px(value: i32, scale: f32) -> i32 {
    (value as f32 * scale).round() as i32
}

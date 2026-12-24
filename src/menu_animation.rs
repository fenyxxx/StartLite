use windows::Win32::System::SystemInformation::GetTickCount64;

const DURATION_MS: u64 = 200;

pub struct MenuAnimation {
    active: bool,
    closing: bool,
    started: u64,
    from_alpha: u8,
    to_alpha: u8,
}

pub struct MenuFrame {
    pub alpha: u8,
    pub done: bool,
}

impl MenuAnimation {
    pub fn idle() -> Self {
        Self {
            active: false,
            closing: false,
            started: 0,
            from_alpha: 255,
            to_alpha: 255,
        }
    }

    pub fn begin(&mut self, from_alpha: u8) {
        self.start(false, from_alpha, 255);
    }

    pub fn begin_close(&mut self, from_alpha: u8) {
        self.start(true, from_alpha, 0);
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.closing = false;
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn frame(&mut self) -> Option<MenuFrame> {
        if !self.active {
            return None;
        }
        let elapsed = unsafe { GetTickCount64() }.saturating_sub(self.started);
        let progress = (elapsed as f32 / DURATION_MS as f32).min(1.0);
        let eased = if self.closing {
            progress * progress
        } else {
            1.0 - (1.0 - progress) * (1.0 - progress)
        };
        let alpha = self.from_alpha as f32
            + (self.to_alpha as f32 - self.from_alpha as f32) * eased;
        let done = progress >= 1.0;
        if done {
            self.active = false;
        }
        Some(MenuFrame {
            alpha: alpha.round().clamp(0.0, 255.0) as u8,
            done,
        })
    }

    fn start(&mut self, closing: bool, from_alpha: u8, to_alpha: u8) {
        self.active = true;
        self.closing = closing;
        self.started = unsafe { GetTickCount64() };
        self.from_alpha = from_alpha;
        self.to_alpha = to_alpha;
    }
}

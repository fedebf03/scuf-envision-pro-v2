//! "Modo mouse": a controller drives the Windows pointer. Left stick moves, right stick scrolls,
//! L2 = left click, R2 = right click. Reads the pad through XInput (physical + injected state).

use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
};
use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};

/// Left trigger value injected while finding which XInput slot is this controller. Far below the
/// 30 games treat as pressed, so it is invisible to them.
pub const PROBE_LT: u8 = 3;
const PROBE_TIME: Duration = Duration::from_millis(400);
const STICK_DEADZONE: f32 = 7849.0;
const TRIGGER_PRESSED: u8 = 30;

fn state(index: u32) -> Option<XINPUT_STATE> {
    let mut s: XINPUT_STATE = unsafe { std::mem::zeroed() };
    (unsafe { XInputGetState(index, &mut s) } == 0).then_some(s)
}

/// 0..1 past the deadzone, squared for fine control near the center.
fn stick(v: i16) -> f32 {
    let a = (v as f32).abs();
    if a < STICK_DEADZONE {
        return 0.0;
    }
    let n = ((a - STICK_DEADZONE) / (32767.0 - STICK_DEADZONE)).min(1.0);
    n * n * (v as f32).signum()
}

fn send_mouse(dx: i32, dy: i32, flags: u32, data: i32) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
}

pub struct MouseMode {
    /// XInput slot of this controller, once known.
    index: Option<u32>,
    probe_until: Instant,
    last: Instant,
    /// Sub-pixel / sub-notch remainders.
    rest: [f32; 3],
    /// Mouse buttons held (VK_LBUTTON / VK_RBUTTON), released through `keys::sync`.
    held: Vec<u16>,
}

impl MouseMode {
    pub fn new() -> Self {
        let pads: Vec<u32> = (0..4).filter(|&i| state(i).is_some()).collect();
        Self {
            // With a single pad there is nothing to find out.
            index: (pads.len() == 1).then(|| pads[0]),
            probe_until: Instant::now() + PROBE_TIME,
            last: Instant::now(),
            rest: [0.0; 3],
            held: Vec::new(),
        }
    }

    /// True while `PROBE_LT` must be injected on this controller.
    pub fn probing(&self) -> bool {
        self.index.is_none() && Instant::now() < self.probe_until
    }

    /// Moves, scrolls and clicks from the current pad state. `speed` 1-100.
    pub fn tick(&mut self, speed: u8) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        if self.index.is_none() {
            let pads: Vec<(u32, XINPUT_STATE)> = (0..4).filter_map(|i| state(i).map(|s| (i, s))).collect();
            self.index = pads
                .iter()
                .find(|(_, s)| s.Gamepad.bLeftTrigger == PROBE_LT)
                .or_else(|| (now >= self.probe_until).then(|| pads.first()).flatten())
                .map(|(i, _)| *i);
            // Even when found, skip this frame: it still carries the probe value.
            return;
        }
        let Some(s) = self.index.and_then(state) else {
            self.release();
            return;
        };
        let g = s.Gamepad;
        let px_per_s = 300.0 + speed.clamp(1, 100) as f32 * 25.0;
        self.rest[0] += stick(g.sThumbLX) * px_per_s * dt;
        self.rest[1] -= stick(g.sThumbLY) * px_per_s * dt;
        // Up to ~12 wheel notches (120 each) per second.
        self.rest[2] += stick(g.sThumbRY) * 1440.0 * dt;
        let (dx, dy) = (self.rest[0].trunc() as i32, self.rest[1].trunc() as i32);
        if dx != 0 || dy != 0 {
            self.rest[0] -= dx as f32;
            self.rest[1] -= dy as f32;
            send_mouse(dx, dy, MOUSEEVENTF_MOVE, 0);
        }
        let wheel = self.rest[2].trunc() as i32;
        if wheel != 0 {
            self.rest[2] -= wheel as f32;
            send_mouse(0, 0, MOUSEEVENTF_WHEEL, wheel);
        }
        let mut want = Vec::new();
        if g.bLeftTrigger > TRIGGER_PRESSED {
            want.push(0x01);
        }
        if g.bRightTrigger > TRIGGER_PRESSED {
            want.push(0x02);
        }
        if want != self.held {
            crate::keys::sync(&self.held, &want);
            self.held = want;
        }
    }

    /// Lets go of any mouse button still held.
    pub fn release(&mut self) {
        crate::keys::release_all(&self.held);
        self.held.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::stick;

    #[test]
    fn stick_deadzone_and_curve() {
        assert_eq!(stick(0), 0.0);
        assert_eq!(stick(7000), 0.0);
        assert_eq!(stick(32767), 1.0);
        assert_eq!(stick(-32768), -1.0);
        let half = stick(20308); // halfway past the deadzone
        assert!((half - 0.25).abs() < 0.01, "{half}");
    }
}

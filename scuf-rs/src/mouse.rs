//! "Modo mouse": a controller drives the Windows pointer like a trackpad. Left stick moves (radial
//! deadzone, acceleration curve, smoothed velocity), right stick scrolls (vertical and horizontal),
//! L2 = left click, R2 = right click. Runs on its own 250 Hz thread so the engine's waits on the
//! controller (keepalive, battery, light) never stall the pointer.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_MOVE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
};
use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};

/// Left trigger value injected while finding which XInput slot is this controller. Far below the
/// 30 games treat as pressed, so it is invisible to them.
pub const PROBE_LT: u8 = 3;
const PROBE_TIME: Duration = Duration::from_millis(400);
const PERIOD: Duration = Duration::from_millis(4);
const STICK_DEADZONE: f32 = 7849.0;
const TRIGGER_PRESSED: u8 = 30;
/// Velocity smoothing time constant: removes the stair steps of the stick reports.
const SMOOTHING: f32 = 0.045;
/// Time pushed to the edge until the extra acceleration is at its maximum (x2).
const BOOST_TIME: f32 = 0.6;

fn state(index: u32) -> Option<XINPUT_STATE> {
    let mut s: XINPUT_STATE = unsafe { std::mem::zeroed() };
    (unsafe { XInputGetState(index, &mut s) } == 0).then_some(s)
}

/// Stick to a direction scaled 0..1 past a radial deadzone (smooth diagonals, no axis snapping).
fn stick(x: i16, y: i16) -> (f32, f32, f32) {
    let (x, y) = (x as f32, y as f32);
    let mag = (x * x + y * y).sqrt();
    if mag < STICK_DEADZONE {
        return (0.0, 0.0, 0.0);
    }
    let n = ((mag - STICK_DEADZONE) / (32767.0 - STICK_DEADZONE)).min(1.0);
    (x / mag, y / mag, n)
}

/// Pointer speed in px/s for a deflection 0..1: slow and precise near the center, fast at the edge.
fn curve(n: f32, speed: u8) -> f32 {
    let max = 500.0 + speed.clamp(1, 100) as f32 * 30.0; // 530..3500 px/s
    if n <= 0.0 { 0.0 } else { 40.0 + (max - 40.0) * n.powf(2.2) }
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

/// Mouse mode running for one controller; stops (releasing any click) when dropped.
pub struct MouseMode {
    stop: Arc<AtomicBool>,
    probing: Arc<AtomicBool>,
    speed: Arc<AtomicU8>,
    thread: Option<JoinHandle<()>>,
}

impl MouseMode {
    pub fn new(speed: u8) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let probing = Arc::new(AtomicBool::new(true));
        let speed = Arc::new(AtomicU8::new(speed));
        let (s, p, v) = (stop.clone(), probing.clone(), speed.clone());
        let thread = std::thread::Builder::new()
            .name("mouse".into())
            .spawn(move || run(&s, &p, &v))
            .ok();
        Self {
            stop,
            probing,
            speed,
            thread,
        }
    }

    /// True while `PROBE_LT` must be injected on this controller.
    pub fn probing(&self) -> bool {
        self.probing.load(Ordering::Relaxed)
    }

    pub fn set_speed(&self, speed: u8) {
        self.speed.store(speed, Ordering::Relaxed);
    }
}

impl Drop for MouseMode {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(stop: &AtomicBool, probing: &AtomicBool, speed: &AtomicU8) {
    let pads: Vec<u32> = (0..4).filter(|&i| state(i).is_some()).collect();
    // With a single pad there is nothing to find out.
    let mut index = (pads.len() == 1).then(|| pads[0]);
    let probe_until = Instant::now() + PROBE_TIME;
    let mut last = Instant::now();
    let mut vel = (0.0f32, 0.0f32);
    let mut boost = 0.0f32;
    let mut rest = [0.0f32; 4];
    let mut held: Vec<u16> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(PERIOD);
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32().min(0.05);
        last = now;
        if index.is_none() {
            let found: Vec<(u32, XINPUT_STATE)> = (0..4).filter_map(|i| state(i).map(|s| (i, s))).collect();
            index = found
                .iter()
                .find(|(_, s)| s.Gamepad.bLeftTrigger == PROBE_LT)
                .or_else(|| (now >= probe_until).then(|| found.first()).flatten())
                .map(|(i, _)| *i);
            continue; // even when found, this frame still carries the probe value
        }
        probing.store(false, Ordering::Relaxed);
        let Some(s) = index.and_then(state) else {
            crate::keys::release_all(&held);
            held.clear();
            vel = (0.0, 0.0);
            continue;
        };
        let g = s.Gamepad;

        // Pointer: target velocity from the curve, extra boost while held at the edge, then smoothed.
        let (dx, dy, n) = stick(g.sThumbLX, g.sThumbLY);
        boost = if n > 0.9 {
            (boost + dt / BOOST_TIME).min(1.0)
        } else {
            (boost - dt * 4.0).max(0.0)
        };
        let v = curve(n, speed.load(Ordering::Relaxed)) * (1.0 + boost);
        let target = (dx * v, -dy * v);
        let k = 1.0 - (-dt / SMOOTHING).exp();
        vel.0 += (target.0 - vel.0) * k;
        vel.1 += (target.1 - vel.1) * k;
        if n == 0.0 && vel.0.abs() < 5.0 && vel.1.abs() < 5.0 {
            vel = (0.0, 0.0);
        }
        rest[0] += vel.0 * dt;
        rest[1] += vel.1 * dt;
        let (mx, my) = (rest[0].trunc() as i32, rest[1].trunc() as i32);
        if mx != 0 || my != 0 {
            rest[0] -= mx as f32;
            rest[1] -= my as f32;
            send_mouse(mx, my, MOUSEEVENTF_MOVE, 0);
        }

        // Scroll: smooth high-resolution wheel deltas, up to ~15 notches (120 each) per second.
        let (sx, sy, sn) = stick(g.sThumbRX, g.sThumbRY);
        let notches = 1800.0 * sn * sn * dt;
        rest[2] += sy * notches;
        rest[3] += sx * notches;
        for (i, flag) in [(2, MOUSEEVENTF_WHEEL), (3, MOUSEEVENTF_HWHEEL)] {
            let d = rest[i].trunc() as i32;
            if d != 0 {
                rest[i] -= d as f32;
                send_mouse(0, 0, flag, d);
            }
        }
        if sn == 0.0 {
            rest[2] = 0.0;
            rest[3] = 0.0;
        }

        let mut want = Vec::new();
        if g.bLeftTrigger > TRIGGER_PRESSED {
            want.push(0x01);
        }
        if g.bRightTrigger > TRIGGER_PRESSED {
            want.push(0x02);
        }
        if want != held {
            crate::keys::sync(&held, &want);
            held = want;
        }
    }
    crate::keys::release_all(&held);
}

#[cfg(test)]
mod tests {
    use super::{curve, stick};

    #[test]
    fn radial_deadzone() {
        assert_eq!(stick(0, 0).2, 0.0);
        assert_eq!(stick(5000, 5000).2, 0.0); // 7071 < deadzone
        let (x, y, n) = stick(32767, 0);
        assert_eq!((x, y, n), (1.0, 0.0, 1.0));
        let (x, y, _) = stick(20000, 20000);
        assert!((x - y).abs() < 1e-6 && (x * x + y * y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn curve_is_gentle_near_center_and_monotonic() {
        assert_eq!(curve(0.0, 50), 0.0);
        assert!(curve(0.1, 50) < 80.0);
        let mut prev = 0.0;
        for i in 1..=10 {
            let v = curve(i as f32 / 10.0, 50);
            assert!(v > prev);
            prev = v;
        }
        assert!(curve(1.0, 100) > curve(1.0, 1));
    }
}

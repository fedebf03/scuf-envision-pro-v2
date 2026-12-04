//! Physical+injected pad state as games see it (XInput slot 0), for the monitor and the macro recorder.

use crate::config::{Output, Step};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

pub fn read() -> Option<PadState> {
    read_slot(0)
}

/// The pad state only when exactly one controller is on XInput, so it cannot belong to another one.
pub fn read_single() -> Option<PadState> {
    let pads: Vec<PadState> = (0..4).filter_map(read_slot).collect();
    (pads.len() == 1).then(|| pads[0])
}

fn read_slot(index: u32) -> Option<PadState> {
    let mut s: XINPUT_STATE = unsafe { std::mem::zeroed() };
    if unsafe { XInputGetState(index, &mut s) } != 0 {
        return None;
    }
    let g = s.Gamepad;
    Some(PadState {
        buttons: g.wButtons as u16,
        lt: g.bLeftTrigger,
        rt: g.bRightTrigger,
        lx: g.sThumbLX,
        ly: g.sThumbLY,
        rx: g.sThumbRX,
        ry: g.sThumbRY,
    })
}

const STICK_DEADZONE: i32 = 8000;
const TRIGGER_DEADZONE: u8 = 30;

fn quantize_stick(v: i16) -> Option<i16> {
    if (v as i32).abs() < STICK_DEADZONE {
        return None;
    }
    let q = ((v as i32 + 2048) / 4096 * 4096).clamp(-32768, 32767);
    Some(q as i16)
}

/// Converts a raw state into a macro step output, dropping noise.
fn to_output(s: &PadState) -> Output {
    let trig = |v: u8| (v > TRIGGER_DEADZONE).then(|| (v / 32 * 32).max(32));
    let (lx, ly) = (quantize_stick(s.lx), quantize_stick(s.ly));
    let (rx, ry) = (quantize_stick(s.rx), quantize_stick(s.ry));
    let left = lx.is_some() || ly.is_some();
    let right = rx.is_some() || ry.is_some();
    Output {
        buttons: s.buttons,
        lt: trig(s.lt),
        rt: trig(s.rt),
        lx: left.then(|| lx.unwrap_or(0)),
        ly: left.then(|| ly.unwrap_or(0)),
        rx: right.then(|| rx.unwrap_or(0)),
        ry: right.then(|| ry.unwrap_or(0)),
    }
}

#[derive(Default)]
pub struct Recording {
    pub running: bool,
    pub steps: Vec<Step>,
}

/// Records pad changes into macro steps. Starts at the first input, ends after 1.5 s idle,
/// 20 s total, or when `stop` is set.
pub fn record(target: Arc<Mutex<Recording>>, stop: Arc<AtomicBool>, notify: impl Fn() + Send + 'static) {
    {
        let mut rec = target.lock().unwrap();
        rec.steps.clear();
        rec.running = true;
    }
    std::thread::spawn(move || {
        let begin = Instant::now();
        let mut current: Option<(Output, Instant)> = None;
        let mut idle_since: Option<Instant> = None;
        while !stop.load(Ordering::Relaxed) && begin.elapsed() < Duration::from_secs(20) {
            let out = read().map(|s| to_output(&s)).unwrap_or_default();
            let now = Instant::now();
            match &current {
                None if !out.is_empty() => current = Some((out, now)),
                Some((prev, since)) if *prev != out => {
                    let ms = now.duration_since(*since).as_millis().max(1) as u32;
                    target.lock().unwrap().steps.push(Step {
                        out: *prev,
                        ms,
                        ..Default::default()
                    });
                    current = Some((out, now));
                    notify();
                }
                _ => {}
            }
            if current.is_some() {
                if out.is_empty() {
                    let since = *idle_since.get_or_insert(now);
                    if now.duration_since(since) > Duration::from_millis(1500) {
                        break;
                    }
                } else {
                    idle_since = None;
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut rec = target.lock().unwrap();
        if let Some((out, since)) = current
            && !out.is_empty()
        {
            rec.steps.push(Step {
                out,
                ms: since.elapsed().as_millis().max(1) as u32,
                ..Default::default()
            });
        }
        // Trailing idle is not part of the macro.
        while rec.steps.last().is_some_and(|s| s.out.is_empty()) {
            rec.steps.pop();
        }
        rec.running = false;
        drop(rec);
        notify();
    });
}

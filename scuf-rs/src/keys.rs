//! PC keyboard/mouse output for the "Tecla / mouse" action (SendInput).

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput,
};

fn input(vk: u16, down: bool) -> INPUT {
    let mouse = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    match (vk, down) {
        (0x01, true) => mouse(MOUSEEVENTF_LEFTDOWN),
        (0x01, false) => mouse(MOUSEEVENTF_LEFTUP),
        (0x02, true) => mouse(MOUSEEVENTF_RIGHTDOWN),
        (0x02, false) => mouse(MOUSEEVENTF_RIGHTUP),
        (0x04, true) => mouse(MOUSEEVENTF_MIDDLEDOWN),
        (0x04, false) => mouse(MOUSEEVENTF_MIDDLEUP),
        _ => {
            // Arrows, media and navigation keys are "extended" keys.
            let extended = matches!(vk, 0x21..=0x2E | 0xA6..=0xB7);
            let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
            if extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        }
    }
}

fn send(events: &[INPUT]) {
    if !events.is_empty() {
        unsafe {
            SendInput(
                events.len() as u32,
                events.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        };
    }
}

/// Presses keys that are new in `now` and releases the ones no longer there (modifiers first on press).
pub fn sync(before: &[u16], now: &[u16]) {
    let mut events: Vec<INPUT> = before
        .iter()
        .filter(|k| !now.contains(k))
        .rev()
        .map(|&k| input(k, false))
        .collect();
    events.extend(now.iter().filter(|k| !before.contains(k)).map(|&k| input(k, true)));
    send(&events);
}

/// Releases everything (connection closing).
pub fn release_all(keys: &[u16]) {
    sync(keys, &[]);
}

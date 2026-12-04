//! Light bar effects. The firmware only takes one uniform color, so the engine streams the color of
//! the effect at each moment.

use crate::config::LightMode;

/// How long the Reactive flash takes to fade back to the base color.
const FLASH_SECS: f32 = 0.35;

fn lerp(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

fn scale(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|v| (v as f32 * k).round() as u8)
}

/// Fully saturated color for a hue in [0, 1).
fn hue(h: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    [r, g, b].map(|v: f32| (v * 255.0).round() as u8)
}

/// Effects that change over time need the color streamed; the others are sent once.
pub fn animated(mode: LightMode) -> bool {
    !matches!(mode, LightMode::Static | LightMode::Battery)
}

/// Color of `mode` at `t` seconds. `speed` 1-100 (about 4 s to 0.4 s per cycle), `battery` in %,
/// `flash` seconds since the last extra button press.
pub fn color_at(
    mode: LightMode,
    color: [u8; 3],
    color2: [u8; 3],
    speed: u8,
    t: f32,
    battery: Option<u32>,
    flash: Option<f32>,
) -> [u8; 3] {
    let period = 4.0 - 3.6 * (speed.clamp(1, 100) as f32 - 1.0) / 99.0;
    let wave = 0.5 - 0.5 * (t / period * std::f32::consts::TAU).cos(); // 0 → 1 → 0
    match mode {
        LightMode::Static => color,
        LightMode::Breathing => scale(color, 0.12 + 0.88 * wave),
        LightMode::Rainbow => hue(t / (period * 2.0)),
        LightMode::Shift => lerp(color, color2, wave),
        LightMode::Battery => match battery {
            Some(b) if b > 50 => lerp([255, 220, 0], [0, 255, 60], (b as f32 - 50.0) / 50.0),
            Some(b) => lerp([255, 0, 0], [255, 220, 0], b as f32 / 50.0),
            None => color,
        },
        LightMode::Reactive => match flash {
            Some(s) if s < FLASH_SECS => lerp(color2, color, s / FLASH_SECS),
            _ => color,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: [u8; 3] = [255, 0, 0];
    const B: [u8; 3] = [0, 0, 255];

    #[test]
    fn static_and_battery() {
        assert_eq!(color_at(LightMode::Static, A, B, 50, 3.0, None, None), A);
        assert_eq!(color_at(LightMode::Battery, A, B, 50, 0.0, Some(100), None), [0, 255, 60]);
        assert_eq!(color_at(LightMode::Battery, A, B, 50, 0.0, Some(0), None), [255, 0, 0]);
        assert_eq!(color_at(LightMode::Battery, A, B, 50, 0.0, Some(50), None), [255, 220, 0]);
    }

    #[test]
    fn shift_goes_between_both_colors() {
        // Speed 1 = 4 s period: color at 0 s, color2 at half the period.
        assert_eq!(color_at(LightMode::Shift, A, B, 1, 0.0, None, None), A);
        assert_eq!(color_at(LightMode::Shift, A, B, 1, 2.0, None, None), B);
    }

    #[test]
    fn breathing_never_fully_off() {
        let dim = color_at(LightMode::Breathing, A, B, 1, 0.0, None, None);
        assert!(dim[0] > 0 && dim[0] < 60);
        assert_eq!(color_at(LightMode::Breathing, A, B, 1, 2.0, None, None), A);
    }

    #[test]
    fn reactive_flash_fades() {
        assert_eq!(color_at(LightMode::Reactive, A, B, 50, 0.0, None, Some(0.0)), B);
        assert_eq!(color_at(LightMode::Reactive, A, B, 50, 0.0, None, Some(1.0)), A);
        assert_eq!(color_at(LightMode::Reactive, A, B, 50, 0.0, None, None), A);
    }

    #[test]
    fn rainbow_is_saturated() {
        for i in 0..20 {
            let c = color_at(LightMode::Rainbow, A, B, 50, i as f32 * 0.37, None, None);
            assert!(c.contains(&255), "{c:?}");
        }
    }
}

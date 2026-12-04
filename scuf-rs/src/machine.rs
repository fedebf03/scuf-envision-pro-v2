//! Pure input→output logic: turns extra-button presses into the injected pad state over time.
//! No I/O here so it can be unit tested with synthetic timestamps.

use crate::config::{Action, Binding, Output, Profile, Repeat, Step, Trigger};
use std::time::{Duration, Instant};

/// Remap/Turbo started by a release-type trigger last this long.
const PULSE: Duration = Duration::from_millis(60);

#[derive(Default, Clone)]
struct ButtonState {
    down: bool,
    since: Option<Instant>,
    long_fired: bool,
    last_down: Option<Instant>,
    double_fired: bool,
    pending_tap: Option<Instant>,
}

struct Active {
    binding: usize,
    src: u16,
    start: Instant,
    held: bool,
    /// For WhileHeld macros released without cancel: stop after this cycle.
    stop_after: Option<u64>,
    released: bool,
    /// Time spent frozen on `until_release` steps (shifts the macro clock).
    paused: Duration,
    last_tick: Instant,
}

pub struct Machine {
    bindings: Vec<Binding>,
    bits: Vec<(String, u16)>,
    states: [ButtonState; 16],
    active: Vec<Active>,
    /// One-shot macros started from the UI ("Probar en el control").
    tests: Vec<(Vec<Step>, Active)>,
    bits_now: u16,
    /// Virtual keys held by Key actions after the last tick.
    keys: Vec<u16>,
}

fn bit_index(bit: u16) -> usize {
    bit.trailing_zeros() as usize
}

impl Machine {
    pub fn new(profile: &Profile, buttons: &[(String, u16)]) -> Self {
        Machine {
            bindings: profile.bindings.clone(),
            bits: buttons.to_vec(),
            states: Default::default(),
            active: Vec::new(),
            tests: Vec::new(),
            bits_now: 0,
            keys: Vec::new(),
        }
    }

    /// Swaps the profile, dropping running actions.
    pub fn set_profile(&mut self, profile: &Profile) {
        self.bindings = profile.bindings.clone();
        self.active.clear();
    }

    pub fn layer(&self) -> u8 {
        self.active
            .iter()
            .rev()
            .find_map(|a| match &self.bindings[a.binding].action {
                Action::Shift { layer, .. } => Some(*layer),
                _ => None,
            })
            .unwrap_or(0)
    }

    fn bit_of(&self, name: &str) -> u16 {
        self.bits.iter().find(|(n, _)| n == name).map(|(_, b)| *b).unwrap_or(0)
    }

    /// Bindings for `bit` on the current layer, falling back to layer 0.
    fn candidates(&self, bit: u16) -> Vec<usize> {
        let layer = self.layer();
        let on = |l: u8| -> Vec<usize> {
            self.bindings
                .iter()
                .enumerate()
                .filter(|(_, b)| b.layer == l && self.bit_of(&b.button) == bit)
                .map(|(i, _)| i)
                .collect()
        };
        let found = on(layer);
        if found.is_empty() && layer != 0 { on(0) } else { found }
    }

    fn has_trigger(&self, cands: &[usize], f: impl Fn(&Trigger) -> bool) -> bool {
        cands.iter().any(|&i| f(&self.bindings[i].trigger))
    }

    fn fire(&mut self, binding: usize, src: u16, now: Instant) {
        let action = &self.bindings[binding].action;
        let toggles = matches!(
            action,
            Action::Toggle { .. }
                | Action::Mouse { .. }
                | Action::Shift { latch: true, .. }
                | Action::Macro {
                    repeat: Repeat::UntilPressedAgain,
                    ..
                }
        );
        if let Some(pos) = self.active.iter().position(|a| a.binding == binding) {
            self.active.remove(pos);
            if toggles {
                return;
            }
        }
        let held = self.bindings[binding].trigger.is_held()
            && !toggles
            && match action {
                Action::Macro {
                    repeat,
                    cancel_on_release,
                    ..
                } => *cancel_on_release || *repeat == Repeat::WhileHeld,
                _ => true,
            };
        self.active.push(Active {
            binding,
            src,
            start: now,
            held,
            stop_after: None,
            released: false,
            paused: Duration::ZERO,
            last_tick: now,
        });
    }

    fn fire_matching(&mut self, bit: u16, now: Instant, pred: impl Fn(&Trigger) -> bool) {
        for i in self.candidates(bit) {
            if pred(&self.bindings[i].trigger) {
                self.fire(i, bit, now);
            }
        }
    }

    /// Plays `steps` once, independent of any button.
    pub fn play(&mut self, steps: Vec<Step>, now: Instant) {
        let a = Active {
            binding: usize::MAX,
            src: 0,
            start: now,
            held: false,
            stop_after: None,
            released: false,
            paused: Duration::ZERO,
            last_tick: now,
        };
        self.tests.push((steps, a));
    }

    /// Feeds a new extra-button bitmask.
    pub fn input(&mut self, bits: u16, now: Instant) {
        let changed = bits ^ self.bits_now;
        self.bits_now = bits;
        for idx in 0..16 {
            let bit = 1u16 << idx;
            if changed & bit == 0 {
                continue;
            }
            if bits & bit != 0 {
                self.on_down(bit, now);
            } else {
                self.on_up(bit, now);
            }
        }
    }

    fn on_down(&mut self, bit: u16, now: Instant) {
        let cands = self.candidates(bit);
        let st = &mut self.states[bit_index(bit)];
        st.down = true;
        st.since = Some(now);
        st.long_fired = false;
        st.double_fired = false;
        let window = cands.iter().find_map(|&i| match self.bindings[i].trigger {
            Trigger::DoubleTap { ms } => Some(Duration::from_millis(ms as u64)),
            _ => None,
        });
        let is_double = match (window, st.last_down) {
            (Some(w), Some(prev)) => now.duration_since(prev) <= w,
            _ => false,
        };
        if is_double {
            st.double_fired = true;
            st.pending_tap = None;
            st.last_down = None;
        } else {
            st.last_down = Some(now);
        }
        self.fire_matching(bit, now, |t| *t == Trigger::Press);
        if is_double {
            self.fire_matching(bit, now, |t| matches!(t, Trigger::DoubleTap { .. }));
        }
    }

    fn on_up(&mut self, bit: u16, now: Instant) {
        let cands = self.candidates(bit);
        let has_double = self.has_trigger(&cands, |t| matches!(t, Trigger::DoubleTap { .. }));
        let st = &mut self.states[bit_index(bit)];
        st.down = false;
        let tap_ok = !st.long_fired && !st.double_fired;
        let defer = has_double && tap_ok;
        if defer {
            let w = cands
                .iter()
                .find_map(|&i| match self.bindings[i].trigger {
                    Trigger::DoubleTap { ms } => Some(ms),
                    _ => None,
                })
                .unwrap_or(300);
            st.pending_tap = Some(st.since.unwrap_or(now) + Duration::from_millis(w as u64));
        }
        for a in self.active.iter_mut().filter(|a| a.src == bit && a.held) {
            a.released = true;
        }
        self.fire_matching(bit, now, |t| *t == Trigger::Release);
        if tap_ok && !defer {
            self.fire_matching(bit, now, |t| *t == Trigger::Tap);
        }
    }

    /// Advances timers (long press, deferred taps). Call often while `busy()`.
    fn timers(&mut self, now: Instant) {
        for idx in 0..16 {
            let bit = 1u16 << idx;
            let st = self.states[idx].clone();
            if st.down && !st.long_fired {
                let cands = self.candidates(bit);
                let long = cands.iter().find_map(|&i| match self.bindings[i].trigger {
                    Trigger::LongPress { ms } => Some(ms),
                    _ => None,
                });
                if let (Some(ms), Some(since)) = (long, st.since)
                    && now.duration_since(since) >= Duration::from_millis(ms as u64)
                {
                    self.states[idx].long_fired = true;
                    self.fire_matching(bit, now, |t| matches!(t, Trigger::LongPress { .. }));
                }
            }
            if let Some(deadline) = st.pending_tap
                && now >= deadline
            {
                self.states[idx].pending_tap = None;
                self.fire_matching(bit, now, |t| *t == Trigger::Tap);
            }
        }
    }

    /// Pointer speed while a "Modo mouse" binding is latched on.
    pub fn mouse(&self) -> Option<u8> {
        self.active.iter().find_map(|a| match self.bindings[a.binding].action {
            Action::Mouse { speed } => Some(speed),
            _ => None,
        })
    }

    /// PC keys (virtual-key codes) that should be down right now.
    pub fn keys(&self) -> &[u16] {
        &self.keys
    }

    /// True while something time-based is running (the engine should tick at ~1 kHz).
    pub fn busy(&self) -> bool {
        let timed = self.active.iter().any(|a| {
            !matches!(
                self.bindings[a.binding].action,
                Action::Toggle { .. } | Action::Shift { .. } | Action::Mouse { .. }
            )
        });
        let pending = self
            .states
            .iter()
            .any(|s| s.pending_tap.is_some() || (s.down && !s.long_fired));
        timed || pending || !self.tests.is_empty()
    }

    /// Computes the pad output at `now`, retiring finished actions.
    pub fn tick(&mut self, now: Instant) -> Output {
        self.timers(now);
        self.keys.clear();
        let mut out = Output::default();
        let mut keep = Vec::with_capacity(self.active.len());
        for mut a in std::mem::take(&mut self.active) {
            let elapsed = now.duration_since(a.start);
            let action = &self.bindings[a.binding].action;
            let produced = match action {
                Action::Remap { out } => {
                    let alive = if a.held { !a.released } else { elapsed < PULSE };
                    alive.then_some(*out)
                }
                Action::Turbo { out, hz } => {
                    let alive = if a.held { !a.released } else { elapsed < PULSE };
                    let period = 1.0 / hz.max(0.5) as f64;
                    let on = (elapsed.as_secs_f64() / period).fract() < 0.5;
                    alive.then(|| if on { *out } else { Output::default() })
                }
                Action::Toggle { out } => Some(*out),
                Action::Mouse { .. } => Some(Output::default()),
                Action::Key { vk, ctrl, shift, alt } => {
                    let alive = if a.held { !a.released } else { elapsed < PULSE };
                    if alive {
                        for (on, k) in [(*ctrl, 0x11), (*shift, 0x10), (*alt, 0x12), (true, *vk)] {
                            if on && !self.keys.contains(&k) {
                                self.keys.push(k);
                            }
                        }
                    }
                    alive.then(Output::default)
                }
                Action::Shift { .. } => (!(a.held && a.released)).then(Output::default),
                Action::Macro {
                    steps,
                    repeat,
                    cancel_on_release,
                } => macro_output(steps, *repeat, *cancel_on_release, &mut a, now, self.bits_now),
            };
            if let Some(o) = produced {
                out.merge(&o);
                keep.push(a);
            }
        }
        self.active = keep;
        let bits_now = self.bits_now;
        self.tests.retain_mut(
            |(steps, a)| match macro_output(steps, Repeat::Once, false, a, now, bits_now) {
                Some(o) => {
                    out.merge(&o);
                    true
                }
                None => false,
            },
        );
        out
    }
}

/// Linear blend of analog axes from `from` to `to` (buttons come from `to`).
fn lerp(from: &Output, to: &Output, f: f32) -> Output {
    let ax = |a: Option<i16>, b: Option<i16>| {
        b.map(|b| (a.unwrap_or(0) as f32 + (b as f32 - a.unwrap_or(0) as f32) * f) as i16)
    };
    let tr = |a: Option<u8>, b: Option<u8>| {
        b.map(|b| (a.unwrap_or(0) as f32 + (b as f32 - a.unwrap_or(0) as f32) * f) as u8)
    };
    Output {
        buttons: to.buttons,
        lt: tr(from.lt, to.lt),
        rt: tr(from.rt, to.rt),
        lx: ax(from.lx, to.lx),
        ly: ax(from.ly, to.ly),
        rx: ax(from.rx, to.rx),
        ry: ax(from.ry, to.ry),
    }
}

fn macro_output(
    steps: &[Step],
    repeat: Repeat,
    cancel_on_release: bool,
    a: &mut Active,
    now: Instant,
    bits_now: u16,
) -> Option<Output> {
    if steps.is_empty() || (cancel_on_release && a.released) {
        return None;
    }
    let total: u64 = steps.iter().map(|s| s.ms.max(1) as u64).sum();
    let dt = now.saturating_duration_since(a.last_tick);
    a.last_tick = now;
    let mut ms = now
        .saturating_duration_since(a.start)
        .saturating_sub(a.paused)
        .as_millis() as u64;
    let src_down = a.src != 0 && bits_now & a.src != 0;
    // Index and absolute end (ms) of the step playing at `pos`.
    let locate = |pos: u64| {
        let mut end = pos / total * total;
        for (i, s) in steps.iter().enumerate() {
            end += s.ms.max(1) as u64;
            if pos < end {
                return (i, end);
            }
        }
        (steps.len() - 1, end)
    };
    if src_down && ms > 0 {
        // If the step we were on last tick is "until release", don't move past its end.
        let (prev_i, prev_end) = locate(ms.saturating_sub((dt.as_millis() as u64).max(1)));
        if steps[prev_i].until_release && ms >= prev_end {
            let back = ms - (prev_end - 1);
            a.paused += Duration::from_millis(back);
            ms = prev_end - 1;
        }
    }
    let cycle = ms / total;
    let limit = match repeat {
        Repeat::Once => Some(1),
        Repeat::Times(n) => Some(n.max(1) as u64),
        Repeat::WhileHeld => {
            if a.released && a.stop_after.is_none() {
                a.stop_after = Some(cycle + 1);
            }
            a.stop_after
        }
        Repeat::WhileButton(bit) => {
            if bits_now & bit == 0 && a.stop_after.is_none() {
                a.stop_after = Some(cycle + 1);
            }
            a.stop_after
        }
        Repeat::UntilPressedAgain => None,
    };
    if limit.is_some_and(|l| cycle >= l) {
        return None;
    }
    let mut t = ms % total;
    for (i, s) in steps.iter().enumerate() {
        let len = s.ms.max(1) as u64;
        if t < len {
            if s.ramp {
                let prev = match i {
                    0 if cycle == 0 => Output::default(),
                    0 => steps[steps.len() - 1].out,
                    _ => steps[i - 1].out,
                };
                return Some(lerp(&prev, &s.out, t as f32 / len as f32));
            }
            return Some(s.out);
        }
        t -= len;
    }
    Some(Output::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Step;

    const P1: u16 = 0x04;
    const A: u16 = 0x1000;
    const B: u16 = 0x2000;

    fn machine(bindings: Vec<Binding>) -> Machine {
        let profile = Profile {
            color: None,
            name: "t".into(),
            games: vec![],
            bindings,
        };
        Machine::new(&profile, &[("P1".into(), P1), ("P2".into(), 0x08)])
    }

    fn bind(trigger: Trigger, action: Action) -> Binding {
        Binding {
            button: "P1".into(),
            layer: 0,
            trigger,
            action,
        }
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn steps(list: &[(Output, u32, bool, bool)]) -> Vec<Step> {
        list.iter()
            .map(|(out, ms, ramp, until_release)| Step {
                out: *out,
                ms: *ms,
                ramp: *ramp,
                until_release: *until_release,
            })
            .collect()
    }

    #[test]
    fn ramp_moves_stick_gradually() {
        let target = Output {
            lx: Some(30000),
            ..Default::default()
        };
        let mut m = machine(vec![bind(
            Trigger::Press,
            Action::Macro {
                steps: steps(&[(target, 100, true, false)]),
                repeat: Repeat::Once,
                cancel_on_release: false,
            },
        )]);
        let t0 = Instant::now();
        m.input(P1, t0);
        let mid = m.tick(ms(t0, 50)).lx.unwrap();
        assert!((14000..16000).contains(&mid), "{mid}");
    }

    #[test]
    fn until_release_holds_step() {
        let mut m = machine(vec![bind(
            Trigger::Press,
            Action::Macro {
                steps: steps(&[
                    (Output::buttons(A), 40, false, true),
                    (Output::buttons(B), 40, false, false),
                ]),
                repeat: Repeat::Once,
                cancel_on_release: false,
            },
        )]);
        let t0 = Instant::now();
        m.input(P1, t0);
        for n in (0..=500).step_by(10) {
            assert_eq!(m.tick(ms(t0, n)).buttons, A, "at {n} ms");
        }
        m.input(0, ms(t0, 505));
        m.tick(ms(t0, 510));
        assert_eq!(m.tick(ms(t0, 520)).buttons, B);
    }

    #[test]
    fn repeats_while_other_button_held() {
        let mut m = machine(vec![bind(
            Trigger::Press,
            Action::Macro {
                steps: steps(&[
                    (Output::buttons(A), 20, false, false),
                    (Output::default(), 20, false, false),
                ]),
                repeat: Repeat::WhileButton(0x08),
                cancel_on_release: false,
            },
        )]);
        let t0 = Instant::now();
        m.input(0x08 | P1, t0);
        assert_eq!(m.tick(ms(t0, 85)).buttons, A, "still looping");
        m.input(P1, ms(t0, 90));
        m.tick(ms(t0, 95));
        assert_eq!(m.tick(ms(t0, 125)).buttons, 0, "stopped after the cycle");
    }

    #[test]
    fn play_runs_once_without_binding() {
        let mut m = machine(vec![]);
        let t0 = Instant::now();
        m.play(steps(&[(Output::buttons(A), 30, false, false)]), t0);
        assert_eq!(m.tick(ms(t0, 10)).buttons, A);
        assert_eq!(m.tick(ms(t0, 40)).buttons, 0);
        assert!(!m.busy());
    }

    #[test]
    fn key_action_holds_keys_with_modifiers() {
        let mut m = machine(vec![bind(
            Trigger::Press,
            Action::Key {
                vk: 0x41,
                ctrl: true,
                shift: false,
                alt: false,
            },
        )]);
        let t0 = Instant::now();
        m.input(P1, t0);
        m.tick(ms(t0, 5));
        assert_eq!(m.keys(), &[0x11, 0x41]);
        m.input(0, ms(t0, 50));
        m.tick(ms(t0, 51));
        assert!(m.keys().is_empty());
    }

    #[test]
    fn remap_lasts_while_held() {
        let mut m = machine(vec![bind(
            Trigger::Press,
            Action::Remap {
                out: Output::buttons(A),
            },
        )]);
        let t0 = Instant::now();
        m.input(P1, t0);
        assert_eq!(m.tick(ms(t0, 500)).buttons, A);
        m.input(0, ms(t0, 600));
        assert_eq!(m.tick(ms(t0, 601)).buttons, 0);
    }

    #[test]
    fn macro_runs_steps_once() {
        let steps = vec![
            Step {
                out: Output::buttons(A),
                ms: 40,
                ..Default::default()
            },
            Step {
                out: Output::buttons(B),
                ms: 40,
                ..Default::default()
            },
        ];
        let mut m = machine(vec![bind(
            Trigger::Press,
            Action::Macro {
                steps,
                repeat: Repeat::Once,
                cancel_on_release: false,
            },
        )]);
        let t0 = Instant::now();
        m.input(P1, t0);
        m.input(0, ms(t0, 5));
        assert_eq!(m.tick(ms(t0, 10)).buttons, A);
        assert_eq!(m.tick(ms(t0, 50)).buttons, B);
        assert_eq!(m.tick(ms(t0, 90)).buttons, 0);
        assert!(!m.busy());
    }

    #[test]
    fn turbo_alternates() {
        let mut m = machine(vec![bind(
            Trigger::Press,
            Action::Turbo {
                out: Output::buttons(A),
                hz: 10.0,
            },
        )]);
        let t0 = Instant::now();
        m.input(P1, t0);
        assert_eq!(m.tick(ms(t0, 10)).buttons, A);
        assert_eq!(m.tick(ms(t0, 60)).buttons, 0);
        assert_eq!(m.tick(ms(t0, 110)).buttons, A);
    }

    #[test]
    fn toggle_latches() {
        let mut m = machine(vec![bind(
            Trigger::Press,
            Action::Toggle {
                out: Output::buttons(A),
            },
        )]);
        let t0 = Instant::now();
        m.input(P1, t0);
        m.input(0, ms(t0, 50));
        assert_eq!(m.tick(ms(t0, 1000)).buttons, A);
        m.input(P1, ms(t0, 1100));
        assert_eq!(m.tick(ms(t0, 1101)).buttons, 0);
    }

    #[test]
    fn mouse_mode_latches_without_pad_output() {
        let mut m = machine(vec![bind(Trigger::Press, Action::Mouse { speed: 70 })]);
        let t0 = Instant::now();
        assert_eq!(m.mouse(), None);
        m.input(P1, t0);
        m.input(0, ms(t0, 50));
        assert_eq!(m.tick(ms(t0, 1000)), Output::default());
        assert_eq!(m.mouse(), Some(70));
        assert!(!m.busy());
        m.input(P1, ms(t0, 1100));
        m.input(0, ms(t0, 1150));
        m.tick(ms(t0, 1200));
        assert_eq!(m.mouse(), None);
    }

    #[test]
    fn tap_vs_long_press() {
        let mut m = machine(vec![
            bind(
                Trigger::Tap,
                Action::Remap {
                    out: Output::buttons(A),
                },
            ),
            bind(
                Trigger::LongPress { ms: 300 },
                Action::Remap {
                    out: Output::buttons(B),
                },
            ),
        ]);
        let t0 = Instant::now();
        m.input(P1, t0);
        m.input(0, ms(t0, 100));
        assert_eq!(m.tick(ms(t0, 101)).buttons, A);
        m.input(P1, ms(t0, 1000));
        assert_eq!(m.tick(ms(t0, 1350)).buttons, B);
        m.input(0, ms(t0, 1400));
        assert_eq!(m.tick(ms(t0, 1401)).buttons, 0);
    }

    #[test]
    fn double_tap_defers_single() {
        let mut m = machine(vec![
            bind(
                Trigger::Tap,
                Action::Remap {
                    out: Output::buttons(A),
                },
            ),
            bind(
                Trigger::DoubleTap { ms: 300 },
                Action::Remap {
                    out: Output::buttons(B),
                },
            ),
        ]);
        let t0 = Instant::now();
        m.input(P1, t0);
        m.input(0, ms(t0, 50));
        assert_eq!(m.tick(ms(t0, 60)).buttons, 0, "single tap waits for the window");
        m.input(P1, ms(t0, 150));
        assert_eq!(m.tick(ms(t0, 160)).buttons, B);
        m.input(0, ms(t0, 200));
        assert_eq!(m.tick(ms(t0, 600)).buttons, 0, "no late single tap after a double");
    }

    #[test]
    fn shift_layer_falls_back_to_base() {
        let mut m = machine(vec![
            Binding {
                button: "P2".into(),
                layer: 0,
                trigger: Trigger::Press,
                action: Action::Shift { layer: 1, latch: false },
            },
            Binding {
                button: "P1".into(),
                layer: 1,
                trigger: Trigger::Press,
                action: Action::Remap {
                    out: Output::buttons(B),
                },
            },
            bind(
                Trigger::Press,
                Action::Remap {
                    out: Output::buttons(A),
                },
            ),
        ]);
        let t0 = Instant::now();
        m.input(P1, t0);
        assert_eq!(m.tick(ms(t0, 1)).buttons, A);
        m.input(0, ms(t0, 10));
        m.input(0x08, ms(t0, 20));
        m.tick(ms(t0, 21));
        m.input(0x08 | P1, ms(t0, 30));
        assert_eq!(m.tick(ms(t0, 31)).buttons, B);
    }
}

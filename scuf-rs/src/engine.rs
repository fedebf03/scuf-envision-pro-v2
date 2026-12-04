//! Background thread that owns the controllers: finds and connects every one, reads paddles, runs a macro
//! machine per controller and injects. Releases them (hardware mode) whenever macros are off, a protected
//! game runs or iCUE is open.

use crate::config::{self, Config, DeviceSettings, LightMode, Output};
use crate::device::{self, Ack, Pad};
use crate::lighting;
use crate::machine::Machine;
use crate::mouse::{self, MouseMode};
use crossbeam_channel::{Receiver, Sender, select, unbounded};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};

pub enum Cmd {
    Config(Box<Config>),
    Processes {
        names: Vec<String>,
        foreground: Option<String>,
    },
    /// Play these steps once on a controller ("Probar en el control"), by serial (`None` = all).
    Test(Option<String>, Vec<config::Step>),
    Shutdown,
}

enum Input {
    Bits(Arc<str>, u16, Instant),
    Lost(Arc<str>, String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Link {
    #[default]
    Searching,
    Connected,
    Disabled,
    Protected(String),
    Icue,
}

/// One connected controller.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceStatus {
    /// Identity: the controller's own USB serial, also through a receiver once seen by cable.
    pub serial: String,
    pub name: String,
    pub wireless: bool,
    /// Pairing id read from the controller (ties its receiver to it).
    pub pairing: Option<String>,
    /// Mouse mode on (this controller drives the pointer).
    pub mouse: bool,
    pub profile: usize,
    pub layer: u8,
    pub extra: u16,
    pub output: Output,
    pub info: DeviceInfo,
    pub resyncs: u32,
    pub reconnects: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Global state (Connected = at least one controller).
    pub link: Link,
    pub error: Option<String>,
    pub processes: Vec<String>,
    pub devices: Vec<DeviceStatus>,
    /// Times the engine thread crashed and was restarted.
    pub restarts: u32,
    // View of the selected controller (filled by `view`).
    pub profile: usize,
    pub layer: u8,
    pub extra: u16,
    pub output: Output,
    pub device: Option<DeviceInfo>,
    pub resyncs: u32,
    pub reconnects: u32,
}

impl Status {
    /// Status as seen for one controller (`None` or unknown serial = the first one).
    pub fn view(&self, serial: Option<&str>) -> Status {
        let mut s = self.clone();
        let d = serial
            .and_then(|x| self.devices.iter().find(|d| d.serial == x))
            .or(self.devices.first());
        if let Some(d) = d {
            s.profile = d.profile;
            s.layer = d.layer;
            s.extra = d.extra;
            s.output = d.output;
            s.device = Some(d.info.clone());
            s.resyncs = d.resyncs;
            s.reconnects = d.reconnects;
        } else if s.link == Link::Connected {
            s.link = Link::Searching;
        }
        s
    }
}

/// What the controller reports about itself (read on connect).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceInfo {
    pub firmware: Option<String>,
    /// Battery %, if the controller reports it.
    pub battery: Option<u32>,
    /// Current values of the configurable properties (prop id, value).
    pub props: Vec<(u8, u32)>,
}

impl DeviceInfo {
    pub fn prop(&self, id: u8) -> Option<u32> {
        self.props.iter().find(|(p, _)| *p == id).map(|(_, v)| *v)
    }
}

/// Properties shown in the Control page.
const READ_PROPS: [u8; 15] = [
    0x02, 0x0b, 0x0d, 0x0e, 0x7a, 0x7b, 0x7c, 0x7d, 0x80, 0x81, 0xdb, 0xdc, 0xdd, 0xde, 0x84,
];

fn read_info(pad: &Pad) -> DeviceInfo {
    let firmware = pad
        .get_prop(0x13)
        .map(|v| format!("{}.{}.{}", v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff));
    DeviceInfo {
        firmware,
        battery: pad.get_prop(0x0f).map(|v| (v & 0xffff) / 10),
        props: READ_PROPS
            .iter()
            .filter_map(|&p| pad.get_prop(p).map(|v| (p, v)))
            .collect(),
    }
}

/// Writes the settings that differ from `old`. Rumble is always (re)sent when it changes.
fn apply_settings(pad: &Pad, new: &DeviceSettings, old: &DeviceSettings) {
    if new.color != old.color
        && let Some(c) = new.color
        && !matches!(pad.set_color(c), Ack::Ok(_))
    {
        crate::log::event("el control no aceptó el color de la tira");
    }
    if new.brightness != old.brightness
        && let Some(b) = new.brightness
    {
        // iCUE uses 660 as 100 %.
        let _ = pad.set_prop(0x02, b.min(100) as u32 * 660 / 100, 2);
    }
    if new.rumble != old.rumble {
        let [l, r] = new.rumble.unwrap_or([100, 100]);
        let _ = pad.set_prop(0x84, l.min(100) as u32, 1);
        let _ = pad.set_prop(0x85, r.min(100) as u32, 1);
    }
    if new.stick_curve != old.stick_curve
        && let Some([l, r]) = new.stick_curve
    {
        let _ = pad.set_prop(0x80, l as u32, 1);
        let _ = pad.set_prop(0x81, r as u32, 1);
    }
    if new.stick_deadzone != old.stick_deadzone
        && let Some([[lmin, lmax], [rmin, rmax]]) = new.stick_deadzone
    {
        for (prop, v) in [(0x7c, lmin), (0xdd, lmax), (0x7d, rmin), (0xde, rmax)] {
            let _ = pad.set_prop(prop, v.min(100) as u32, 1);
        }
    }
    if new.trigger_deadzone != old.trigger_deadzone
        && let Some([[lmin, lmax], [rmin, rmax]]) = new.trigger_deadzone
    {
        for (prop, v) in [(0x7a, lmin), (0xdb, lmax), (0x7b, rmin), (0xdc, rmax)] {
            let _ = pad.set_prop(prop, v.min(100) as u32, 1);
        }
    }
    if new.eco != old.eco
        && let Some(e) = new.eco
    {
        let _ = pad.set_prop(0x0b, e as u32, 1);
    }
    if new.auto_off_min != old.auto_off_min
        && let Some(m) = new.auto_off_min
    {
        let _ = pad.set_prop(0x0d, (m > 0) as u32, 1);
        if m > 0 {
            let _ = pad.set_prop(0x0e, m * 60_000, 4);
        }
    }
}

pub struct Engine {
    tx: Sender<Cmd>,
    status: Arc<Mutex<Status>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(config: Config, notify: impl Fn() + Send + 'static) -> Engine {
        let (tx, rx) = unbounded();
        let status = Arc::new(Mutex::new(Status::default()));
        let st = status.clone();
        let thread = std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || {
                let notify = Arc::new(notify);
                let mut restarts = 0u32;
                loop {
                    let (cfg, rx2, st2, n) = (config.clone(), rx.clone(), st.clone(), notify.clone());
                    let result =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(cfg, rx2, st2, move || n())));
                    if result.is_ok() {
                        break; // normal shutdown
                    }
                    restarts += 1;
                    crate::log::event(&format!("el motor falló y se reinicia (vez {restarts})"));
                    st.lock().unwrap_or_else(|e| e.into_inner()).restarts = restarts;
                    std::thread::sleep(Duration::from_secs(1));
                }
            })
            .expect("spawn engine");
        let watcher_tx = tx.clone();
        std::thread::Builder::new()
            .name("watcher".into())
            .spawn(move || crate::watcher::run(watcher_tx))
            .expect("spawn watcher");
        Engine {
            tx,
            status,
            thread: Some(thread),
        }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn status(&self) -> std::sync::MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Releases the controllers and waits for the thread to finish.
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn button_bits(config: &Config) -> Vec<(String, u16)> {
    config.buttons.iter().map(|b| (b.name.clone(), b.bit)).collect()
}

/// One connected controller with its own connection, macro machine and health state.
struct Slot {
    /// Identity used for configuration and status (see `DeviceStatus::serial`).
    serial: Arc<str>,
    /// USB serial of the device actually connected (the receiver's when wireless).
    usb: Arc<str>,
    wireless: bool,
    pairing: Option<String>,
    pad: Pad,
    stop: Arc<AtomicBool>,
    reader: JoinHandle<()>,
    machine: Machine,
    profile: usize,
    last_sent: Output,
    extra: u16,
    applied: DeviceSettings,
    info: DeviceInfo,
    last_keepalive: Instant,
    last_battery: Instant,
    /// Consecutive keepalives without a reply.
    misses: u8,
    resyncs: u32,
    /// PC keys currently held by this controller's Key actions.
    keys_down: Vec<u16>,
    /// Profile chosen with the S1+S2 combo (until the app restarts).
    combo_profile: Option<usize>,
    /// When S1+S2 started being held, and whether it already fired.
    combo_since: Option<(Instant, bool)>,
    /// Mouse mode, while on.
    mouse: Option<MouseMode>,
    /// Light effect clock, last streamed frame and last extra button press (Reactive).
    light_start: Instant,
    last_light: Instant,
    flash: Option<Instant>,
}

impl Slot {
    /// `taken`: identities of the controllers already connected.
    fn open(dev: &device::Found, taken: &[Arc<str>], input: Sender<Input>, config: &Config) -> std::io::Result<Slot> {
        let (pad, reader) = Pad::open(dev)?;
        let pairing = pad.pairing_id();
        // Through a receiver, use the controller's own serial if it was ever connected by cable. Never
        // an identity another connected controller already has: its paddles would drive that one.
        let identity = pairing
            .as_deref()
            .filter(|_| dev.wireless)
            .and_then(|p| config.controllers.iter().find(|c| c.pairing.as_deref() == Some(p)))
            .map(|c| c.serial.as_str())
            .filter(|id| !taken.iter().any(|t| **t == **id))
            .unwrap_or(dev.serial.as_str());
        let settings = config.settings_for(identity).clone();
        // Pad::open already set rumble to 100/100.
        apply_settings(
            &pad,
            &settings,
            &DeviceSettings {
                rumble: Some([100, 100]),
                ..Default::default()
            },
        );
        let info = read_info(&pad);
        let serial: Arc<str> = identity.into();
        let stop = Arc::new(AtomicBool::new(false));
        let (s, key) = (stop.clone(), serial.clone());
        let reader = std::thread::Builder::new().name("reader".into()).spawn(move || {
            let tx = input.clone();
            let k = key.clone();
            let res = reader.run(s, |bits| {
                let _ = tx.send(Input::Bits(k.clone(), bits, Instant::now()));
            });
            if let Err(e) = res {
                let _ = input.send(Input::Lost(key, e.to_string()));
            }
        })?;
        let profile = profile_for(config, &serial, None, None);
        Ok(Slot {
            serial,
            usb: dev.serial.as_str().into(),
            wireless: dev.wireless,
            pairing,
            pad,
            stop,
            reader,
            machine: Machine::new(&config.profiles[profile], &button_bits(config)),
            profile,
            last_sent: Output::default(),
            extra: 0,
            applied: settings,
            info,
            last_keepalive: Instant::now(),
            last_battery: Instant::now(),
            misses: 0,
            resyncs: 0,
            keys_down: Vec::new(),
            combo_profile: None,
            combo_since: None,
            mouse: None,
            light_start: Instant::now(),
            last_light: Instant::now(),
            flash: None,
        })
    }

    fn close(mut self, release: bool) {
        crate::keys::release_all(&self.keys_down);
        self.mouse = None; // stops its thread and lets go of any click
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.reader.join();
        if release { self.pad.release() } else { self.pad.forget() }
    }

    fn reset_machine(&mut self, config: &Config) {
        self.machine = Machine::new(&config.profiles[self.profile], &button_bits(config));
        self.last_sent = Output::default();
        let _ = self.pad.send(&self.last_sent);
        self.extra = 0;
    }

    /// Injection, keepalive/health and battery. Returns a reason if the connection must be rebuilt.
    fn service(&mut self, config: &Config) -> Option<String> {
        let mut out = self.machine.tick(Instant::now());
        // Mouse mode follows its latched binding ("Modo mouse" action of the active profile).
        match (self.machine.mouse(), &self.mouse) {
            (Some(speed), None) => {
                self.mouse = Some(MouseMode::new(speed));
                crate::log::event(&format!("{}: modo mouse activado", self.serial));
            }
            (None, Some(_)) => {
                self.mouse = None;
                crate::log::event(&format!("{}: modo mouse desactivado", self.serial));
            }
            (Some(speed), Some(m)) => m.set_speed(speed),
            (None, None) => {}
        }
        if self.mouse.as_ref().is_some_and(|m| m.probing()) {
            out.lt = Some(mouse::PROBE_LT);
        }
        if out != self.last_sent {
            match self.pad.send(&out) {
                Ok(()) => self.last_sent = out,
                Err(e) => return Some(format!("falló la inyección ({e})")),
            }
        }
        let keys = self.machine.keys();
        if keys != self.keys_down.as_slice() {
            crate::keys::sync(&self.keys_down, keys);
            self.keys_down = keys.to_vec();
        }
        self.combo(config);
        let frame = Duration::from_millis(if self.wireless { 100 } else { 40 });
        if self.animated() && self.last_light.elapsed() >= frame {
            self.last_light = Instant::now();
            if let Some(c) = self.color(config) {
                self.pad.set_color_fast(c);
            }
        }
        if self.last_battery.elapsed() >= Duration::from_secs(60) {
            self.info.battery = self.pad.get_prop(0x0f).map(|v| (v & 0xffff) / 10);
            self.last_battery = Instant::now();
        }
        // Keepalive + mode check every 2 s (4 s while a macro runs, to avoid stalling it). The controller
        // falls back to hardware mode by itself (reset, sleep, USB suspend) and the keepalive is acked even
        // then, so the mode is read every time.
        let every = Duration::from_secs(if self.machine.busy() { 4 } else { 2 });
        if self.last_keepalive.elapsed() < every {
            return None;
        }
        self.last_keepalive = Instant::now();
        let ack = self.pad.keepalive();
        if ack == Ack::NoReply {
            self.misses += 1;
            return (self.misses >= 3).then(|| "el control dejó de responder".into());
        }
        self.misses = 0;
        let dropped = match ack {
            Ack::Rejected(status) => Some(format!("keepalive rechazado (status {status:#04x})")),
            _ => match self.pad.mode() {
                Some(2) | None => None,
                Some(m) => Some(format!("modo {m}")),
            },
        };
        if let Some(why) = dropped {
            crate::log::event(&format!(
                "{}: salió del modo software ({why}); re-sincronizando",
                self.serial
            ));
            let [l, r] = self.applied.rumble.unwrap_or([100, 100]);
            if !self.pad.start_session(l, r) {
                return Some("no se pudo re-sincronizar".into());
            }
            apply_settings(
                &self.pad,
                &self.applied,
                &DeviceSettings {
                    rumble: self.applied.rumble,
                    ..Default::default()
                },
            );
            self.reset_machine(config);
            self.resyncs += 1;
        } else if let Some(color) = self.color(config) {
            // Software mode does not keep the light bar color on its own; refresh it.
            let _ = self.pad.set_color(color);
        }
        None
    }

    /// Light bar color now: the effect applied to the active profile's color, else the controller's.
    fn color(&self, config: &Config) -> Option<[u8; 3]> {
        let base = config
            .profiles
            .get(self.profile)
            .and_then(|p| p.color)
            .or(self.applied.color);
        let mode = self.applied.light_mode.unwrap_or_default();
        if mode == LightMode::Static {
            return base;
        }
        Some(lighting::color_at(
            mode,
            base.unwrap_or([34, 211, 238]),
            self.applied.color2.unwrap_or([255, 255, 255]),
            self.applied.light_speed.unwrap_or(50),
            self.light_start.elapsed().as_secs_f32(),
            self.info.battery,
            self.flash.map(|f| f.elapsed().as_secs_f32()),
        ))
    }

    fn animated(&self) -> bool {
        lighting::animated(self.applied.light_mode.unwrap_or_default())
    }

    /// New extra-button state from the controller: Reactive flash and macros.
    fn input(&mut self, bits: u16, t: Instant) {
        if bits & !self.extra != 0 {
            self.flash = Some(t);
        }
        self.extra = bits;
        self.machine.input(bits, t);
    }

    /// Holding S1+S2 for 800 ms cycles this controller's profile.
    fn combo(&mut self, config: &Config) {
        let bit = |n: &str| config.buttons.iter().find(|b| b.name == n).map_or(0, |b| b.bit);
        let combo = bit("S1") | bit("S2");
        if !config.combo_profile_switch || combo == 0 || self.extra & combo != combo {
            self.combo_since = None;
            return;
        }
        let (since, fired) = *self.combo_since.get_or_insert((Instant::now(), false));
        if fired || since.elapsed() < Duration::from_millis(800) {
            return;
        }
        self.combo_since = Some((since, true));
        let next = (self.profile + 1) % config.profiles.len();
        self.combo_profile = Some(next);
        crate::log::event(&format!(
            "{}: perfil cambiado con S1+S2 a {}",
            self.serial, config.profiles[next].name
        ));
    }

    /// Sets the profile, resetting the macros and applying the profile's color.
    fn set_profile(&mut self, p: usize, config: &Config) {
        self.profile = p;
        self.machine.set_profile(&config.profiles[p]);
        if let Some(c) = self.color(config) {
            let _ = self.pad.set_color(c);
        }
    }
}

/// Profile for a controller: its own fixed choice, else the game in focus, else the default.
fn profile_for(config: &Config, serial: &str, foreground: Option<&str>, combo: Option<usize>) -> usize {
    let fixed = combo.or(config.controller(serial).and_then(|c| c.profile));
    let auto = config
        .auto_switch
        .then(|| {
            let fg = foreground?;
            config
                .profiles
                .iter()
                .position(|p| p.games.iter().any(|g| config::matches_pattern(g, fg)))
        })
        .flatten();
    fixed
        .or(auto)
        .unwrap_or(config.active_profile)
        .min(config.profiles.len() - 1)
}

fn run(mut config: Config, rx: Receiver<Cmd>, status: Arc<Mutex<Status>>, notify: impl Fn()) {
    unsafe { timeBeginPeriod(1) };
    let (in_tx, in_rx) = unbounded::<Input>();
    let mut slots: Vec<Slot> = Vec::new();
    // Per-serial counters that survive reconnections, and when each serial last failed to open.
    let mut reconnects: Vec<(Arc<str>, u32)> = Vec::new();
    let mut failed: Vec<(String, Instant)> = Vec::new();
    let mut last_scan: Option<Instant> = None;
    let mut protected: Option<String> = None;
    let mut icue = false;
    let mut foreground: Option<String> = None;
    let mut processes: Vec<String> = Vec::new();
    let mut error: Option<String> = None;

    loop {
        let blocked = if !config.enabled {
            Some(Link::Disabled)
        } else if let Some(p) = &protected {
            Some(Link::Protected(p.clone()))
        } else if icue {
            Some(Link::Icue)
        } else {
            None
        };
        if let Some(link) = &blocked {
            for s in slots.drain(..) {
                crate::log::event(&format!("{}: control liberado ({link:?})", s.serial));
                s.close(true);
            }
        } else if last_scan.is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
            last_scan = Some(Instant::now());
            let found = device::discover();
            // Unplugged controllers.
            let mut i = 0;
            while i < slots.len() {
                if found.iter().any(|f| *f.serial == *slots[i].usb) {
                    i += 1;
                } else {
                    let s = slots.remove(i);
                    crate::log::event(&format!("{}: desconectado", s.serial));
                    s.close(false);
                }
            }
            // New controllers (retry a failed one every 2 s).
            failed.retain(|(_, t)| t.elapsed() < Duration::from_secs(2));
            for dev in found {
                if slots.iter().any(|s| *s.usb == dev.serial) || failed.iter().any(|(f, _)| *f == dev.serial) {
                    continue;
                }
                let taken: Vec<Arc<str>> = slots.iter().map(|s| s.serial.clone()).collect();
                match Slot::open(&dev, &taken, in_tx.clone(), &config) {
                    Ok(s) => {
                        crate::log::event(&format!(
                            "{}: conectado{} (firmware {}, {})",
                            s.serial,
                            if s.wireless { " por receptor" } else { "" },
                            s.info.firmware.as_deref().unwrap_or("?"),
                            s.pad.ctl_path
                        ));
                        slots.push(s);
                        error = None;
                    }
                    // A receiver whose controller is off or plugged in by cable has no injection channel.
                    Err(e) if dev.wireless && e.kind() == std::io::ErrorKind::NotFound => {
                        failed.push((dev.serial, Instant::now()));
                    }
                    Err(e) => {
                        crate::log::event(&format!("{}: no se pudo abrir: {e}", dev.serial));
                        error = Some(format!("No se pudo abrir el control: {e}"));
                        failed.push((dev.serial, Instant::now()));
                    }
                }
            }
        }

        for s in slots.iter_mut() {
            let p = profile_for(&config, &s.serial, foreground.as_deref(), s.combo_profile);
            if p != s.profile {
                s.set_profile(p, &config);
            }
        }

        let link = blocked.clone().unwrap_or(if slots.is_empty() {
            Link::Searching
        } else {
            Link::Connected
        });
        let devices = slots
            .iter()
            .map(|s| DeviceStatus {
                serial: s.serial.to_string(),
                name: config.controller(&s.serial).map(|c| c.name.clone()).unwrap_or_default(),
                wireless: s.wireless,
                pairing: s.pairing.clone(),
                mouse: s.mouse.is_some(),
                profile: s.profile,
                layer: s.machine.layer(),
                extra: s.extra,
                output: s.last_sent,
                info: s.info.clone(),
                resyncs: s.resyncs,
                reconnects: reconnects.iter().find(|(k, _)| *k == s.serial).map_or(0, |(_, n)| *n),
            })
            .collect();
        {
            let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
            let new_status = Status {
                link,
                error: error.clone(),
                processes: processes.clone(),
                devices,
                restarts: st.restarts,
                ..Default::default()
            };
            if *st != new_status {
                *st = new_status;
                drop(st);
                notify();
            }
        }

        let busy = slots.iter().any(|s| s.machine.busy());
        let mouse = slots.iter().any(|s| s.mouse.is_some());
        let animated = slots.iter().any(|s| s.animated());
        // The pointer has its own thread; 20 ms is enough to end the probe and stream light effects.
        let timeout = Duration::from_millis(match (busy, mouse || animated) {
            (true, _) => 1,
            (_, true) => 20,
            _ => 100,
        });
        select! {
            recv(rx) -> cmd => match cmd {
                Ok(Cmd::Config(c)) => {
                    config = *c;
                    if config.profiles.is_empty() {
                        config.profiles = Config::default().profiles;
                    }
                    for s in slots.iter_mut() {
                        s.combo_profile = s.combo_profile.filter(|p| *p < config.profiles.len());
                        s.profile = s.profile.min(config.profiles.len() - 1);
                        s.machine = Machine::new(&config.profiles[s.profile], &button_bits(&config));
                        s.machine.input(s.extra, Instant::now());
                        let wanted = config.settings_for(&s.serial).clone();
                        if s.applied != wanted {
                            apply_settings(&s.pad, &wanted, &s.applied);
                            s.applied = wanted;
                            s.info = read_info(&s.pad);
                        }
                    }
                }
                Ok(Cmd::Processes { names, foreground: fg }) => {
                    protected = names
                        .iter()
                        .find(|n| config.protected_games.iter().any(|p| config::matches_pattern(p, n)))
                        .cloned();
                    icue = names.iter().any(|n| n.eq_ignore_ascii_case("iCUE.exe"));
                    foreground = fg;
                    processes = names;
                }
                Ok(Cmd::Test(serial, steps)) => {
                    for s in slots.iter_mut().filter(|s| serial.as_deref().is_none_or(|x| x == &*s.serial)) {
                        s.machine.play(steps.clone(), Instant::now());
                    }
                }
                Ok(Cmd::Shutdown) | Err(_) => break,
            },
            recv(in_rx) -> input => match input {
                Ok(Input::Bits(key, bits, t)) => {
                    if let Some(s) = slots.iter_mut().find(|s| s.serial == key) {
                        s.input(bits, t);
                    }
                }
                Ok(Input::Lost(key, e)) => {
                    if let Some(i) = slots.iter().position(|s| s.serial == key) {
                        crate::log::event(&format!("{key}: se perdió el control: {e}"));
                        slots.remove(i).close(false);
                        error = Some(format!("Se perdió un control: {e}"));
                    }
                }
                Err(_) => {}
            },
            default(timeout) => {}
        }

        // Service every controller; rebuild the ones that failed (next scan reopens them).
        let mut i = 0;
        while i < slots.len() {
            if let Some(reason) = slots[i].service(&config) {
                let s = slots.remove(i);
                crate::log::event(&format!("{}: reconectando: {reason}", s.serial));
                match reconnects.iter_mut().find(|(k, _)| *k == s.serial) {
                    Some((_, n)) => *n += 1,
                    None => reconnects.push((s.serial.clone(), 1)),
                }
                s.close(false);
                error = Some(format!("Reconectando: {reason}"));
                last_scan = None;
            } else {
                i += 1;
            }
        }
    }

    for s in slots.drain(..) {
        s.close(true);
    }
    unsafe { timeEndPeriod(1) };
}

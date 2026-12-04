//! Background thread that owns the controller: connects, reads paddles, runs the machine and injects.
//! It releases the controller (hardware mode) whenever macros are off, a protected game runs or iCUE is open.

use crate::config::{self, Config, DeviceSettings, Output};
use crate::device::{self, Ack, Pad};
use crate::machine::Machine;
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
    /// Play these steps once on the controller ("Probar en el control").
    Test(Vec<config::Step>),
    Shutdown,
}

enum Input {
    Bits(u16, Instant),
    Lost(String),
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub link: Link,
    pub profile: usize,
    pub layer: u8,
    pub extra: u16,
    pub output: Output,
    pub error: Option<String>,
    pub processes: Vec<String>,
    pub device: Option<DeviceInfo>,
    /// Times the controller dropped out of software mode and was re-synced.
    pub resyncs: u32,
    /// Times the connection was rebuilt from scratch.
    pub reconnects: u32,
    /// Times the engine thread crashed and was restarted.
    pub restarts: u32,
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
    {
        let _ = pad.set_color(c);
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

    /// Releases the controller and waits for the thread to finish.
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Connection {
    pad: Pad,
    stop: Arc<AtomicBool>,
    reader: JoinHandle<()>,
    last_keepalive: Instant,
    last_battery: Instant,
    /// Consecutive health checks without a reply.
    misses: u8,
    applied: DeviceSettings,
    info: DeviceInfo,
}

impl Connection {
    fn open(input: Sender<Input>, settings: &DeviceSettings) -> std::io::Result<Connection> {
        let (pad, reader) = Pad::open()?;
        // Pad::open already set rumble to 100/100.
        apply_settings(
            &pad,
            settings,
            &DeviceSettings {
                rumble: Some([100, 100]),
                ..Default::default()
            },
        );
        let info = read_info(&pad);
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let reader = std::thread::Builder::new().name("reader".into()).spawn(move || {
            let tx = input.clone();
            let res = reader.run(s, |bits| {
                let _ = tx.send(Input::Bits(bits, Instant::now()));
            });
            if let Err(e) = res {
                let _ = input.send(Input::Lost(e.to_string()));
            }
        })?;
        Ok(Connection {
            pad,
            stop,
            reader,
            last_keepalive: Instant::now(),
            last_battery: Instant::now(),
            misses: 0,
            applied: settings.clone(),
            info,
        })
    }

    fn close(self, release: bool) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.reader.join();
        if release { self.pad.release() } else { self.pad.forget() }
    }
}

fn button_bits(config: &Config) -> Vec<(String, u16)> {
    config.buttons.iter().map(|b| (b.name.clone(), b.bit)).collect()
}

fn run(mut config: Config, rx: Receiver<Cmd>, status: Arc<Mutex<Status>>, notify: impl Fn()) {
    unsafe { timeBeginPeriod(1) };
    let (in_tx, in_rx) = unbounded::<Input>();
    let mut profile = config.active_profile.min(config.profiles.len().saturating_sub(1));
    let mut machine = Machine::new(&config.profiles[profile], &button_bits(&config));
    let mut conn: Option<Connection> = None;
    let mut last_attempt: Option<Instant> = None;
    let mut last_sent = Output::default();
    let mut protected: Option<String> = None;
    let mut icue = false;
    let mut foreground: Option<String> = None;
    let mut processes: Vec<String> = Vec::new();
    let mut extra = 0u16;
    let mut error: Option<String> = None;
    let mut resyncs = 0u32;
    let mut reconnects = 0u32;

    loop {
        let link = if !config.enabled {
            Link::Disabled
        } else if let Some(p) = &protected {
            Link::Protected(p.clone())
        } else if icue {
            Link::Icue
        } else if conn.is_some() {
            Link::Connected
        } else {
            Link::Searching
        };
        let want = matches!(link, Link::Connected | Link::Searching);
        if !want {
            if let Some(c) = conn.take() {
                crate::log::event(&format!("control liberado ({link:?})"));
                c.close(true);
                machine = Machine::new(&config.profiles[profile], &button_bits(&config));
                last_sent = Output::default();
                extra = 0;
            }
        } else if conn.is_none() && last_attempt.is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
            last_attempt = Some(Instant::now());
            if device::is_present() {
                match Connection::open(in_tx.clone(), &config.device) {
                    Ok(c) => {
                        crate::log::event(&format!(
                            "conectado (firmware {})",
                            c.info.firmware.as_deref().unwrap_or("?")
                        ));
                        conn = Some(c);
                        error = None;
                    }
                    Err(e) => {
                        crate::log::event(&format!("no se pudo abrir el control: {e}"));
                        error = Some(format!("No se pudo abrir el control: {e}"));
                    }
                }
            }
        }

        let target = config
            .auto_switch
            .then(|| {
                let fg = foreground.as_deref()?;
                config
                    .profiles
                    .iter()
                    .position(|p| p.games.iter().any(|g| config::matches_pattern(g, fg)))
            })
            .flatten()
            .unwrap_or(config.active_profile)
            .min(config.profiles.len() - 1);
        if target != profile {
            profile = target;
            machine.set_profile(&config.profiles[profile]);
        }

        let new_status = Status {
            link: if want && conn.is_some() { Link::Connected } else { link },
            profile,
            layer: machine.layer(),
            extra,
            output: last_sent,
            error: error.clone(),
            processes: processes.clone(),
            device: conn.as_ref().map(|c| c.info.clone()),
            resyncs,
            reconnects,
            restarts: 0,
        };
        {
            let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
            let new_status = Status {
                restarts: s.restarts,
                ..new_status
            };
            if *s != new_status {
                *s = new_status;
                drop(s);
                notify();
            }
        }

        let timeout = if conn.is_some() && machine.busy() {
            Duration::from_millis(1)
        } else {
            Duration::from_millis(200)
        };
        select! {
            recv(rx) -> cmd => match cmd {
                Ok(Cmd::Config(c)) => {
                    config = *c;
                    if config.profiles.is_empty() {
                        config.profiles = Config::default().profiles;
                    }
                    profile = profile.min(config.profiles.len() - 1);
                    machine = Machine::new(&config.profiles[profile], &button_bits(&config));
                    machine.input(extra, Instant::now());
                    if let Some(c) = conn.as_mut()
                        && c.applied != config.device
                    {
                        apply_settings(&c.pad, &config.device, &c.applied);
                        c.applied = config.device.clone();
                        c.info = read_info(&c.pad);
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
                Ok(Cmd::Test(steps)) => {
                    if conn.is_some() {
                        machine.play(steps, Instant::now());
                    }
                }
                Ok(Cmd::Shutdown) | Err(_) => break,
            },
            recv(in_rx) -> input => match input {
                Ok(Input::Bits(bits, t)) => {
                    extra = bits;
                    if conn.is_some() {
                        machine.input(bits, t);
                    }
                }
                Ok(Input::Lost(e)) => {
                    if let Some(c) = conn.take() {
                        c.close(false);
                    }
                    crate::log::event(&format!("se perdió el control: {e}"));
                    error = Some(format!("Se perdió el control: {e}"));
                    machine = Machine::new(&config.profiles[profile], &button_bits(&config));
                    last_sent = Output::default();
                    extra = 0;
                }
                Err(_) => {}
            },
            default(timeout) => {}
        }

        let mut lost: Option<String> = None;
        if let Some(c) = conn.as_mut() {
            let out = machine.tick(Instant::now());
            if out != last_sent {
                match c.pad.send(&out) {
                    Ok(()) => last_sent = out,
                    Err(e) => lost = Some(format!("falló la inyección ({e})")),
                }
            }
            if c.last_battery.elapsed() >= Duration::from_secs(60) {
                c.info.battery = c.pad.get_prop(0x0f).map(|v| (v & 0xffff) / 10);
                c.last_battery = Instant::now();
            }
            // Keepalive with ack every 2 s (4 s while a macro runs, to avoid stalling it). The ack tells us
            // right away if the controller fell back to hardware mode (reset, sleep, USB suspend).
            let every = Duration::from_secs(if machine.busy() { 4 } else { 2 });
            if lost.is_none() && c.last_keepalive.elapsed() >= every {
                c.last_keepalive = Instant::now();
                let ack = c.pad.keepalive();
                let dropped = match ack {
                    Ack::Rejected(status) => Some(format!("keepalive rechazado (status {status:#04x})")),
                    // The keepalive is acked even in hardware mode, so the mode must be read every time.
                    Ack::Ok(_) => match c.pad.mode() {
                        Some(2) | None => None,
                        Some(m) => Some(format!("modo {m}")),
                    },
                    _ => None,
                };
                match ack {
                    Ack::NoReply => {
                        c.misses += 1;
                        if c.misses >= 3 {
                            lost = Some("el control dejó de responder".into());
                        }
                    }
                    _ => c.misses = 0,
                }
                if let Some(why) = dropped {
                    crate::log::event(&format!("el control salió del modo software ({why}); re-sincronizando"));
                    let [l, r] = c.applied.rumble.unwrap_or([100, 100]);
                    if c.pad.start_session(l, r) {
                        apply_settings(
                            &c.pad,
                            &c.applied,
                            &DeviceSettings {
                                rumble: c.applied.rumble,
                                ..Default::default()
                            },
                        );
                        machine = Machine::new(&config.profiles[profile], &button_bits(&config));
                        last_sent = Output::default();
                        let _ = c.pad.send(&last_sent);
                        extra = 0;
                        resyncs += 1;
                    } else {
                        lost = Some("no se pudo re-sincronizar".into());
                    }
                } else if let Some(color) = c.applied.color {
                    // Software mode does not keep the light bar color on its own; refresh it.
                    let _ = c.pad.set_color(color);
                }
            }
        }
        if let Some(reason) = lost
            && let Some(c) = conn.take()
        {
            crate::log::event(&format!("reconectando: {reason}"));
            reconnects += 1;
            c.close(false);
            error = Some(format!("Reconectando: {reason}"));
            machine = Machine::new(&config.profiles[profile], &button_bits(&config));
            last_sent = Output::default();
            extra = 0;
            last_attempt = None;
        }
    }

    if let Some(c) = conn.take() {
        c.close(true);
    }
    unsafe { timeEndPeriod(1) };
}

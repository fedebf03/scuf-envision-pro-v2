//! Background thread that owns the controller: connects, reads paddles, runs the machine and injects.
//! It releases the controller (hardware mode) whenever macros are off, a protected game runs or iCUE is open.

use crate::config::{self, Config, Output};
use crate::device::{self, Pad};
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
            .spawn(move || run(config, rx, st, notify))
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
}

impl Connection {
    fn open(input: Sender<Input>) -> std::io::Result<Connection> {
        let (pad, reader) = Pad::open()?;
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
        })
    }

    fn close(self, release: bool) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.reader.join();
        if release {
            self.pad.release();
        }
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
                c.close(true);
                machine = Machine::new(&config.profiles[profile], &button_bits(&config));
                last_sent = Output::default();
                extra = 0;
            }
        } else if conn.is_none() && last_attempt.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            last_attempt = Some(Instant::now());
            if device::is_present() {
                match Connection::open(in_tx.clone()) {
                    Ok(c) => {
                        conn = Some(c);
                        error = None;
                    }
                    Err(e) => error = Some(format!("No se pudo abrir el control: {e}")),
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
        };
        {
            let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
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
                    error = Some(format!("Se perdió el control: {e}"));
                    machine = Machine::new(&config.profiles[profile], &button_bits(&config));
                    last_sent = Output::default();
                    extra = 0;
                }
                Err(_) => {}
            },
            default(timeout) => {}
        }

        if let Some(c) = conn.as_mut() {
            let out = machine.tick(Instant::now());
            if out != last_sent {
                if let Err(e) = c.pad.send(&out) {
                    error = Some(format!("Error al inyectar: {e}"));
                }
                last_sent = out;
            }
            if c.last_keepalive.elapsed() >= Duration::from_secs(5) {
                let _ = c.pad.keepalive();
                c.last_keepalive = Instant::now();
            }
        }
    }

    if let Some(c) = conn.take() {
        c.close(true);
    }
    unsafe { timeEndPeriod(1) };
}

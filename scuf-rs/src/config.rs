//! Persistent configuration: profiles, bindings, protected games. Stored as JSON in %APPDATA%\ScufMacros.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// XUSB button bits (bytes 2-3 of the injected report).
pub const PAD_BUTTONS: &[(&str, u16)] = &[
    ("A", 0x1000),
    ("B", 0x2000),
    ("X", 0x4000),
    ("Y", 0x8000),
    ("LB", 0x0100),
    ("RB", 0x0200),
    ("L3", 0x0040),
    ("R3", 0x0080),
    ("Arriba", 0x0001),
    ("Abajo", 0x0002),
    ("Izq", 0x0004),
    ("Der", 0x0008),
    ("Start", 0x0010),
    ("Back", 0x0020),
    ("Guide", 0x0400),
];

/// Keys offered by the "Tecla / mouse" action: (Windows virtual-key code, name).
pub const KEYS: &[(u16, &str)] = &[
    (0x01, "Clic izquierdo"),
    (0x02, "Clic derecho"),
    (0x04, "Clic central"),
    (0x20, "Espacio"),
    (0x0D, "Enter"),
    (0x1B, "Esc"),
    (0x09, "Tab"),
    (0x08, "Retroceso"),
    (0x10, "Shift"),
    (0x11, "Ctrl"),
    (0x12, "Alt"),
    (0x26, "Flecha arriba"),
    (0x28, "Flecha abajo"),
    (0x25, "Flecha izq."),
    (0x27, "Flecha der."),
    (0xB3, "Play/Pausa"),
    (0xB0, "Siguiente pista"),
    (0xB1, "Pista anterior"),
    (0xAF, "Subir volumen"),
    (0xAE, "Bajar volumen"),
    (0xAD, "Silenciar"),
    (0x2C, "Impr Pant"),
    (0x70, "F1"),
    (0x71, "F2"),
    (0x72, "F3"),
    (0x73, "F4"),
    (0x74, "F5"),
    (0x75, "F6"),
    (0x76, "F7"),
    (0x77, "F8"),
    (0x78, "F9"),
    (0x79, "F10"),
    (0x7A, "F11"),
    (0x7B, "F12"),
    (0x30, "0"),
    (0x31, "1"),
    (0x32, "2"),
    (0x33, "3"),
    (0x34, "4"),
    (0x35, "5"),
    (0x36, "6"),
    (0x37, "7"),
    (0x38, "8"),
    (0x39, "9"),
    (0x41, "A"),
    (0x42, "B"),
    (0x43, "C"),
    (0x44, "D"),
    (0x45, "E"),
    (0x46, "F"),
    (0x47, "G"),
    (0x48, "H"),
    (0x49, "I"),
    (0x4A, "J"),
    (0x4B, "K"),
    (0x4C, "L"),
    (0x4D, "M"),
    (0x4E, "N"),
    (0x4F, "O"),
    (0x50, "P"),
    (0x51, "Q"),
    (0x52, "R"),
    (0x53, "S"),
    (0x54, "T"),
    (0x55, "U"),
    (0x56, "V"),
    (0x57, "W"),
    (0x58, "X"),
    (0x59, "Y"),
    (0x5A, "Z"),
];

pub fn key_name(vk: u16) -> String {
    KEYS.iter()
        .find(|(k, _)| *k == vk)
        .map_or(format!("0x{vk:02X}"), |(_, n)| n.to_string())
}

pub fn button_names(mask: u16) -> String {
    let names: Vec<&str> = PAD_BUTTONS
        .iter()
        .filter(|(_, b)| mask & b != 0)
        .map(|(n, _)| *n)
        .collect();
    names.join("+")
}

/// What the pad should report on top of the physical input. `None` axes keep the physical value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    #[serde(default)]
    pub buttons: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lt: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rt: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lx: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ly: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rx: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ry: Option<i16>,
}

impl Output {
    pub fn buttons(buttons: u16) -> Self {
        Self {
            buttons,
            ..Default::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Layers `other` on top: buttons are OR'ed, analog axes from `other` win.
    pub fn merge(&mut self, other: &Output) {
        self.buttons |= other.buttons;
        self.lt = other.lt.or(self.lt);
        self.rt = other.rt.or(self.rt);
        self.lx = other.lx.or(self.lx);
        self.ly = other.ly.or(self.ly);
        self.rx = other.rx.or(self.rx);
        self.ry = other.ry.or(self.ry);
    }

    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.buttons != 0 {
            parts.push(button_names(self.buttons));
        }
        if let Some(v) = self.lt {
            parts.push(format!("LT {}%", v as u32 * 100 / 255));
        }
        if let Some(v) = self.rt {
            parts.push(format!("RT {}%", v as u32 * 100 / 255));
        }
        if self.lx.is_some() || self.ly.is_some() {
            parts.push("Stick izq".into());
        }
        if self.rx.is_some() || self.ry.is_some() {
            parts.push("Stick der".into());
        }
        if parts.is_empty() {
            "Nada (espera)".into()
        } else {
            parts.join(" + ")
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub out: Output,
    pub ms: u32,
    /// Sticks/triggers move gradually from the previous step's values instead of jumping.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ramp: bool,
    /// After `ms`, keep this step while the triggering button is still held.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub until_release: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    Press,
    Release,
    Tap,
    LongPress { ms: u32 },
    DoubleTap { ms: u32 },
}

impl Trigger {
    pub const ALL: [Trigger; 5] = [
        Trigger::Press,
        Trigger::Tap,
        Trigger::LongPress { ms: 350 },
        Trigger::DoubleTap { ms: 300 },
        Trigger::Release,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Trigger::Press => "Al presionar",
            Trigger::Release => "Al soltar",
            Trigger::Tap => "Toque corto",
            Trigger::LongPress { .. } => "Pulsación larga",
            Trigger::DoubleTap { .. } => "Doble toque",
        }
    }

    /// Actions started by these triggers stay alive while the button is held.
    pub fn is_held(&self) -> bool {
        matches!(
            self,
            Trigger::Press | Trigger::LongPress { .. } | Trigger::DoubleTap { .. }
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    Once,
    Times(u32),
    WhileHeld,
    UntilPressedAgain,
    /// Loops while another extra button (this bit) is held.
    WhileButton(u16),
}

impl Repeat {
    pub fn label(&self) -> &'static str {
        match self {
            Repeat::Once => "Una vez",
            Repeat::Times(_) => "N veces",
            Repeat::WhileHeld => "Mientras lo mantengo",
            Repeat::UntilPressedAgain => "Hasta volver a apretar",
            Repeat::WhileButton(_) => "Mientras otro botón esté apretado",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// The paddle acts as these buttons/axes while held.
    Remap { out: Output },
    Macro {
        steps: Vec<Step>,
        repeat: Repeat,
        cancel_on_release: bool,
    },
    /// Rapid fire while held.
    Turbo { out: Output, hz: f32 },
    /// First trigger latches the output on, the next one releases it.
    Toggle { out: Output },
    /// Switches the other buttons to another layer (while held, or latched).
    Shift { layer: u8, latch: bool },
    /// Keyboard key, mouse button or media key on the PC (Windows virtual-key code), while held.
    Key {
        vk: u16,
        ctrl: bool,
        shift: bool,
        alt: bool,
    },
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Action::Remap { .. } => "Remapeo",
            Action::Macro { .. } => "Macro",
            Action::Turbo { .. } => "Turbo",
            Action::Toggle { .. } => "Mantener (toggle)",
            Action::Shift { .. } => "Capa (shift)",
            Action::Key { .. } => "Tecla / mouse",
        }
    }

    pub fn defaults() -> [Action; 6] {
        [
            Action::Remap {
                out: Output::buttons(0x1000),
            },
            Action::Macro {
                steps: vec![
                    Step {
                        out: Output::buttons(0x1000),
                        ms: 40,
                        ..Default::default()
                    },
                    Step {
                        out: Output::default(),
                        ms: 20,
                        ..Default::default()
                    },
                ],
                repeat: Repeat::Once,
                cancel_on_release: false,
            },
            Action::Turbo {
                out: Output::buttons(0x1000),
                hz: 12.0,
            },
            Action::Toggle {
                out: Output::buttons(0x1000),
            },
            Action::Shift { layer: 1, latch: false },
            Action::Key {
                vk: 0x20,
                ctrl: false,
                shift: false,
                alt: false,
            },
        ]
    }

    pub fn summary(&self) -> String {
        match self {
            Action::Remap { out } => format!("→ {}", out.describe()),
            Action::Macro { steps, .. } => {
                let pressed: Vec<String> = steps
                    .iter()
                    .filter(|s| !s.out.is_empty())
                    .map(|s| s.out.describe())
                    .collect();
                format!(
                    "Macro: {}",
                    if pressed.is_empty() {
                        "vacía".into()
                    } else {
                        pressed.join(" › ")
                    }
                )
            }
            Action::Turbo { out, hz } => format!("Turbo {} a {hz:.0} Hz", out.describe()),
            Action::Toggle { out } => format!("Toggle {}", out.describe()),
            Action::Shift { layer, latch } => format!("Capa {layer}{}", if *latch { " (fija)" } else { "" }),
            Action::Key { vk, ctrl, shift, alt } => {
                let mut s = String::new();
                for (on, m) in [(ctrl, "Ctrl+"), (shift, "Shift+"), (alt, "Alt+")] {
                    if *on {
                        s.push_str(m);
                    }
                }
                format!("Tecla {s}{}", key_name(*vk))
            }
        }
    }
}

/// Controller hardware settings. `None` = leave whatever the controller has.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviceSettings {
    #[serde(default)]
    pub color: Option<[u8; 3]>,
    /// 0-100 %.
    #[serde(default)]
    pub brightness: Option<u8>,
    /// Left/right motor scale, 0-100 %. Always sent on connect (100/100 when unset) because the mode change resets it.
    #[serde(default)]
    pub rumble: Option<[u8; 2]>,
    /// Left/right stick response curve preset (1 Exponential, 2 Linear, 3 Dynamic, 4 Aggressive).
    #[serde(default)]
    pub stick_curve: Option<[u8; 2]>,
    /// Left/right stick deadzone [min, max] in %.
    #[serde(default)]
    pub stick_deadzone: Option<[[u8; 2]; 2]>,
    /// Left/right trigger deadzone [min, max] in %.
    #[serde(default)]
    pub trigger_deadzone: Option<[[u8; 2]; 2]>,
    #[serde(default)]
    pub eco: Option<bool>,
    /// Auto power-off in minutes, 0 = never.
    #[serde(default)]
    pub auto_off_min: Option<u32>,
    /// Light bar effect (unset = fixed color).
    #[serde(default)]
    pub light_mode: Option<LightMode>,
    /// Second color for the Shift and Reactive effects.
    #[serde(default)]
    pub color2: Option<[u8; 3]>,
    /// Effect speed, 1-100.
    #[serde(default)]
    pub light_speed: Option<u8>,
}

/// Light bar effects, computed by the app (the firmware only takes one color at a time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightMode {
    #[default]
    Static,
    Breathing,
    Rainbow,
    /// Fades back and forth between `color` and `color2`.
    Shift,
    /// Green → yellow → red with the battery level.
    Battery,
    /// `color`, flashing `color2` on every extra button press.
    Reactive,
}

pub const LIGHT_MODES: [(LightMode, &str); 6] = [
    (LightMode::Static, "Fijo"),
    (LightMode::Breathing, "Respirar"),
    (LightMode::Rainbow, "Arcoíris"),
    (LightMode::Shift, "Alternar"),
    (LightMode::Battery, "Batería"),
    (LightMode::Reactive, "Reactivo"),
];

/// "Modo mouse": the left stick moves the Windows pointer, L2/R2 click, the right stick scrolls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MouseConfig {
    /// Extra button (P1, S1, G3...) that turns it on and off on the controller that pressed it.
    /// That button stops running its own binding. `None` = mouse mode disabled.
    #[serde(default)]
    pub button: Option<String>,
    /// Pointer speed, 1-100.
    #[serde(default = "default_mouse_speed")]
    pub speed: u8,
}

fn default_mouse_speed() -> u8 {
    50
}

impl Default for MouseConfig {
    fn default() -> Self {
        Self {
            button: None,
            speed: default_mouse_speed(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControllerConfig {
    pub serial: String,
    pub name: String,
    /// Profile used by this controller; `None` = the global default / automatic switching.
    #[serde(default)]
    pub profile: Option<usize>,
    #[serde(default)]
    pub settings: DeviceSettings,
    /// Pairing id seen by cable: a receiver reporting it is this controller.
    #[serde(default)]
    pub pairing: Option<String>,
}

impl Config {
    pub fn controller(&self, serial: &str) -> Option<&ControllerConfig> {
        self.controllers.iter().find(|c| c.serial == serial)
    }

    /// The controller's entry, created on first use (inherits the global hardware settings).
    pub fn controller_mut(&mut self, serial: &str) -> &mut ControllerConfig {
        if let Some(i) = self.controllers.iter().position(|c| c.serial == serial) {
            return &mut self.controllers[i];
        }
        self.controllers.push(ControllerConfig {
            serial: serial.to_string(),
            name: format!("Control {}", self.controllers.len() + 1),
            profile: None,
            settings: self.device.clone(),
            pairing: None,
        });
        self.controllers.last_mut().expect("just pushed")
    }

    pub fn settings_for(&self, serial: &str) -> &DeviceSettings {
        self.controller(serial).map_or(&self.device, |c| &c.settings)
    }
}

pub const CURVES: [(u8, &str); 4] = [(1, "Exponencial"), (2, "Lineal"), (3, "Dinámica"), (4, "Agresiva")];

/// A macro stored in the library, reusable across buttons and profiles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedMacro {
    pub name: String,
    pub steps: Vec<Step>,
    #[serde(default = "repeat_once")]
    pub repeat: Repeat,
    #[serde(default)]
    pub cancel_on_release: bool,
}

fn repeat_once() -> Repeat {
    Repeat::Once
}

impl SavedMacro {
    pub fn to_action(&self) -> Action {
        Action::Macro {
            steps: self.steps.clone(),
            repeat: self.repeat,
            cancel_on_release: self.cancel_on_release,
        }
    }

    pub fn total_ms(&self) -> u32 {
        self.steps.iter().map(|s| s.ms).sum()
    }
}

#[derive(Serialize, Deserialize)]
struct MacroFile {
    scuf_macros: u32,
    macros: Vec<SavedMacro>,
}

#[derive(Serialize, Deserialize)]
struct ProfileFile {
    scuf_profile: u32,
    profile: Profile,
}

pub fn export_macros(path: &std::path::Path, macros: &[SavedMacro]) -> Result<(), String> {
    let file = MacroFile {
        scuf_macros: 1,
        macros: macros.to_vec(),
    };
    std::fs::write(path, serde_json::to_string_pretty(&file).expect("serializes")).map_err(|e| e.to_string())
}

pub fn import_macros(path: &std::path::Path) -> Result<Vec<SavedMacro>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let file: MacroFile = serde_json::from_str(&text).map_err(|_| "no es un archivo de macros válido".to_string())?;
    Ok(file.macros)
}

pub fn export_profile(path: &std::path::Path, profile: &Profile) -> Result<(), String> {
    let file = ProfileFile {
        scuf_profile: 1,
        profile: profile.clone(),
    };
    std::fs::write(path, serde_json::to_string_pretty(&file).expect("serializes")).map_err(|e| e.to_string())
}

pub fn import_profile(path: &std::path::Path) -> Result<Profile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let file: ProfileFile = serde_json::from_str(&text).map_err(|_| "no es un archivo de perfil válido".to_string())?;
    Ok(file.profile)
}

/// `base`, or `base (2)`, `base (3)`… so it does not collide with `taken`.
pub fn unique_name<'a>(base: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    let exists = |n: &str| taken.clone().any(|t| t.eq_ignore_ascii_case(n));
    if !exists(base) {
        return base.to_string();
    }
    (2..)
        .map(|i| format!("{base} ({i})"))
        .find(|n| !exists(n))
        .expect("infinite range")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    pub button: String,
    #[serde(default)]
    pub layer: u8,
    pub trigger: Trigger,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    /// Light bar color while this profile is active (overrides the controller's color).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Executable names that activate this profile automatically when focused.
    #[serde(default)]
    pub games: Vec<String>,
    #[serde(default)]
    pub bindings: Vec<Binding>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonDef {
    pub name: String,
    /// Bit in col04 byte 5 (low) | byte 6 (high).
    pub bit: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub buttons: Vec<ButtonDef>,
    pub profiles: Vec<Profile>,
    pub active_profile: usize,
    #[serde(default)]
    pub library: Vec<SavedMacro>,
    /// Hardware settings for controllers without their own entry in `controllers`.
    #[serde(default)]
    pub device: DeviceSettings,
    /// Per-controller name, profile and hardware settings, by USB serial.
    #[serde(default)]
    pub controllers: Vec<ControllerConfig>,
    #[serde(default = "yes")]
    pub auto_switch: bool,
    /// While any of these processes runs, the app releases the controller completely.
    pub protected_games: Vec<String>,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "yes")]
    pub close_to_tray: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Hold S1+S2 for a second on a controller to cycle its profile.
    #[serde(default = "yes")]
    pub combo_profile_switch: bool,
    /// Quit the app (instead of only releasing the controllers) when a protected game opens.
    #[serde(default)]
    pub exit_on_protected: bool,
    #[serde(default)]
    pub mouse: MouseConfig,
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        let bits = [
            ("P1", 0x0004),
            ("P2", 0x0008),
            ("P3", 0x0010),
            ("P4", 0x0020),
            ("S1", 0x0040),
            ("S2", 0x0080),
            ("G1", 0x0400),
            ("G2", 0x0800),
            ("G3", 0x1000),
            ("G4", 0x2000),
            ("G5", 0x4000),
        ];
        let macro_xab = Action::Macro {
            steps: vec![
                Step {
                    out: Output::buttons(0x4000),
                    ms: 40,
                    ..Default::default()
                },
                Step {
                    out: Output::default(),
                    ms: 20,
                    ..Default::default()
                },
                Step {
                    out: Output::buttons(0x1000),
                    ms: 40,
                    ..Default::default()
                },
                Step {
                    out: Output::default(),
                    ms: 20,
                    ..Default::default()
                },
                Step {
                    out: Output::buttons(0x2000),
                    ms: 40,
                    ..Default::default()
                },
                Step {
                    out: Output::default(),
                    ms: 20,
                    ..Default::default()
                },
            ],
            repeat: Repeat::Once,
            cancel_on_release: false,
        };
        let library = match &macro_xab {
            Action::Macro { steps, .. } => vec![SavedMacro {
                name: "X › A › B".into(),
                steps: steps.clone(),
                repeat: Repeat::Once,
                cancel_on_release: false,
            }],
            _ => vec![],
        };
        Config {
            buttons: bits
                .iter()
                .map(|(n, b)| ButtonDef {
                    name: n.to_string(),
                    bit: *b,
                })
                .collect(),
            profiles: vec![Profile {
                color: None,
                name: "Predeterminado".into(),
                games: vec![],
                bindings: vec![Binding {
                    button: "P1".into(),
                    layer: 0,
                    trigger: Trigger::Press,
                    action: macro_xab,
                }],
            }],
            active_profile: 0,
            library,
            device: DeviceSettings::default(),
            controllers: vec![],
            auto_switch: true,
            protected_games: DEFAULT_PROTECTED.iter().map(|s| s.to_string()).collect(),
            start_with_windows: false,
            start_minimized: false,
            close_to_tray: true,
            enabled: true,
            combo_profile_switch: true,
            exit_on_protected: false,
            mouse: MouseConfig::default(),
        }
    }
}

/// Games/anticheat services with kernel anticheat or rules against macros. `*` is a wildcard.
pub const DEFAULT_PROTECTED: &[&str] = &[
    "FC2*.exe",
    "EAAntiCheat.GameService.exe",
    "bf6.exe",
    "BF2042.exe",
    "r5apex*.exe",
    "cod.exe",
    "VALORANT-Win64-Shipping.exe",
    "FortniteClient-Win64-Shipping.exe",
    "BEService.exe",
    "EasyAntiCheat*.exe",
];

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ScufMacros")
}

fn path() -> PathBuf {
    dir().join("config.json")
}

pub fn load() -> Config {
    match std::fs::read_to_string(path()) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            let backup = dir().join("config.invalid.json");
            let _ = std::fs::write(&backup, &text);
            eprintln!("config inválida ({e}), guardada en {}", backup.display());
            Config::default()
        }),
        Err(_) => Config::default(),
    }
}

/// Keeps one backup per day of the previous config (last 7 days) in `%APPDATA%\ScufMacros\backups`.
fn backup() {
    let src = path();
    if !src.exists() {
        return;
    }
    let backups = dir().join("backups");
    let _ = std::fs::create_dir_all(&backups);
    let day = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400);
    let target = backups.join(format!("config-{day}.json"));
    if !target.exists() {
        let _ = std::fs::copy(&src, &target);
    }
    let mut files: Vec<_> = std::fs::read_dir(&backups)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    while files.len() > 7 {
        let _ = std::fs::remove_file(files.remove(0));
    }
}

pub fn save(config: &Config) -> std::io::Result<()> {
    std::fs::create_dir_all(dir())?;
    backup();
    let tmp = dir().join("config.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(config).expect("config serializes"))?;
    std::fs::rename(tmp, path())
}

/// Case-insensitive match with `*` wildcards.
pub fn matches_pattern(pattern: &str, name: &str) -> bool {
    let p = pattern.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == n;
    }
    let mut rest = n.as_str();
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            match rest.strip_prefix(part) {
                Some(r) => rest = r,
                None => return false,
            }
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            match rest.find(part) {
                Some(pos) => rest = &rest[pos + part.len()..],
                None => return false,
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard() {
        assert!(matches_pattern("FC2*.exe", "fc27.exe"));
        assert!(matches_pattern("EasyAntiCheat*.exe", "EasyAntiCheat_EOS.exe"));
        assert!(!matches_pattern("FC2*.exe", "fcleaner.exe"));
        assert!(matches_pattern("cod.exe", "COD.EXE"));
        assert!(!matches_pattern("cod.exe", "xcod.exe"));
    }

    #[test]
    fn merge_or_buttons_last_analog_wins() {
        let mut a = Output {
            buttons: 0x1000,
            lt: Some(10),
            ..Default::default()
        };
        a.merge(&Output {
            buttons: 0x2000,
            lt: Some(200),
            rx: Some(5),
            ..Default::default()
        });
        assert_eq!(
            a,
            Output {
                buttons: 0x3000,
                lt: Some(200),
                rx: Some(5),
                ..Default::default()
            }
        );
    }

    #[test]
    fn config_roundtrip() {
        let c = Config::default();
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(c, back);
    }
}

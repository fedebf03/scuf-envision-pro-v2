//! Talks to SCUF Envision Pro controllers (wired PID 0x434D, receiver 0x434E/0x5046) through SCUF's own
//! driver. Several controllers at once: each is identified by its USB serial. See HALLAZGOS.md.
//! HID page 0xFF42 usage 1: Bragi commands (wired col03, receiver col02). Usage 2: extra buttons in software
//! mode (wired col04, receiver col03). \\.\ScufOneCtl<n>: injection.

use crate::config::Output;
use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetCaps,
};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_IDW, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::core::GUID;

/// Wired controller, receiver (idle), receiver (controller paired and on).
const PIDS: [(u16, bool); 3] = [(0x434d, false), (0x434e, true), (0x5046, true)];
const HID_GUID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
const IOCTL_INJECT: u32 = 0x22E848;
const SOFTWARE_MODE: &[u8] = &[0x02, 0x08, 0x01, 0x03, 0x00, 0x02];
const HARDWARE_MODE: &[u8] = &[0x02, 0x08, 0x01, 0x03, 0x00, 0x01];
const KEEPALIVE: &[u8] = &[0x02, 0x08, 0x12];
const WAIT_OBJECT_0: u32 = 0;

struct Handle(HANDLE);
// Raw Win32 handles are safe to use from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn open(path: &str, access: u32, flags: u32) -> io::Result<Handle> {
    let w = wide(path);
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            flags,
            null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(Handle(h))
    }
}

fn hid_paths() -> Vec<String> {
    unsafe {
        let mut len = 0u32;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &HID_GUID, null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT)
            != CR_SUCCESS
        {
            return vec![];
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(
            &HID_GUID,
            null(),
            buf.as_mut_ptr(),
            len,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
        {
            return vec![];
        }
        String::from_utf16_lossy(&buf)
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }
}

/// (usage page, usage) of a HID collection.
fn hid_usage(path: &str) -> Option<(u16, u16)> {
    let h = open(path, 0, 0).ok()?;
    unsafe {
        let mut pp = 0;
        if HidD_GetPreparsedData(h.0, &mut pp) == 0 {
            return None;
        }
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        let status = HidP_GetCaps(pp, &mut caps);
        HidD_FreePreparsedData(pp);
        // HIDP_STATUS_SUCCESS
        (status == 0x0011_0000).then_some((caps.UsagePage, caps.Usage))
    }
}

/// A controller found on the system (not opened yet).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// USB serial of the device (controller, or receiver when wireless). Stable across reconnects.
    pub serial: String,
    pub wireless: bool,
    col03: String,
    col04: String,
    /// Bragi link byte: 0x08 wired, 0x09 through the receiver.
    link: u8,
}

/// `\\?\hid#vid_2e95&pid_434d&mi_04&col03#9&21192933&0&0002#{guid}` → USB serial of the composite device.
fn usb_serial(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('#').collect();
    let instance = format!("HID\\{}\\{}", parts.get(1)?, parts.get(2)?).to_ascii_uppercase();
    let w = wide(&instance);
    unsafe {
        let mut node = 0u32;
        if CM_Locate_DevNodeW(&mut node, w.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return None;
        }
        // Up to the USB device: HID collection → USB interface (MI_04) → composite device, or straight
        // from the collection to the device when it has a single interface (idle receiver, PID 0x5046).
        for _ in 0..3 {
            let mut parent = 0u32;
            if CM_Get_Parent(&mut parent, node, 0) != CR_SUCCESS {
                return None;
            }
            node = parent;
            let mut buf = [0u16; 256];
            if CM_Get_Device_IDW(node, buf.as_mut_ptr(), buf.len() as u32, 0) != CR_SUCCESS {
                return None;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let id = String::from_utf16_lossy(&buf[..len]).to_ascii_uppercase();
            if id.starts_with("USB\\") && !id.contains("&MI_") {
                return id.rsplit('\\').next().map(String::from);
            }
        }
        None
    }
}

/// All connected controllers, grouped from their HID collections.
pub fn discover() -> Vec<Found> {
    let mut groups: Vec<(String, u16, Option<String>, Option<String>)> = Vec::new();
    for path in hid_paths() {
        let l = path.to_ascii_lowercase();
        if !l.contains("vid_2e95") {
            continue;
        }
        let Some(&(pid, _)) = PIDS.iter().find(|(pid, _)| l.contains(&format!("pid_{pid:04x}"))) else {
            continue;
        };
        // The receiver lacks the headset collection, so collection numbers shift: go by usage instead.
        let col = match hid_usage(&path) {
            Some((0xff42, 1)) => 3,
            Some((0xff42, 2)) => 4,
            _ => continue,
        };
        // Same physical device = same instance prefix (`9&21192933&0`), differing only in the last part.
        let instance = l.split('#').nth(2).unwrap_or("");
        let key = format!("{pid:04x}:{}", instance.rsplit_once('&').map_or(instance, |(a, _)| a));
        let idx = match groups.iter().position(|g| g.0 == key) {
            Some(i) => i,
            None => {
                groups.push((key, pid, None, None));
                groups.len() - 1
            }
        };
        if col == 3 {
            groups[idx].2 = Some(path);
        } else {
            groups[idx].3 = Some(path);
        }
    }
    groups
        .into_iter()
        .filter_map(|(key, pid, col03, col04)| {
            let (col03, col04) = (col03?, col04?);
            let wireless = PIDS.iter().any(|(p, w)| *p == pid && *w);
            let serial = usb_serial(&col03).unwrap_or(key);
            Some(Found {
                serial,
                wireless,
                col03,
                col04,
                link: if wireless { 0x09 } else { 0x08 },
            })
        })
        .collect()
}

/// Serial reported by `\\.\ScufOneCtl<n>` (the injection IOCTL returns it as UTF-16).
fn ctl_serial(h: &Handle) -> Option<String> {
    let mut out = [0u8; 64];
    let mut n = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h.0,
            IOCTL_INJECT,
            null(),
            0,
            out.as_mut_ptr() as *mut c_void,
            64,
            &mut n,
            null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    let units: Vec<u16> = out[..n as usize]
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&c| c != 0)
        .collect();
    Some(String::from_utf16_lossy(&units).to_ascii_uppercase())
}

/// Opens the `ScufOneCtl<n>` whose serial matches. Never another device's channel: a receiver without its
/// controller has none (NotFound), and taking a free one would inject into the wrong controller.
fn open_ctl(serial: &str) -> io::Result<(Handle, String)> {
    for n in 0..5 {
        let path = format!(r"\\.\ScufOneCtl{n}");
        let Ok(h) = open(&path, GENERIC_READ | GENERIC_WRITE, 0) else {
            continue;
        };
        if ctl_serial(&h).is_some_and(|s| s == serial) {
            return Ok((h, path));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no se encontró el canal ScufOneCtl del control",
    ))
}

/// `02 08 06 00 1b 00 00 00` + 9×R 9×G 9×B: write of the RGB file on handle 0.
fn color_frame(rgb: [u8; 3]) -> Vec<u8> {
    let mut b = vec![0x02, 0x08, 0x06, 0x00, 0x1b, 0x00, 0x00, 0x00];
    for c in rgb {
        b.extend(std::iter::repeat_n(c, 9));
    }
    b
}

fn write(h: &Handle, data: &[u8]) -> io::Result<()> {
    let mut n = 0u32;
    if unsafe { WriteFile(h.0, data.as_ptr(), data.len() as u32, &mut n, null_mut()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// One overlapped read with a timeout. `Ok(None)` on timeout.
fn read_timeout(h: HANDLE, event: HANDLE, buf: &mut [u8], ms: u32) -> io::Result<Option<u32>> {
    let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
    ov.hEvent = event;
    let mut n = 0u32;
    if unsafe { ReadFile(h, buf.as_mut_ptr(), buf.len() as u32, &mut n, &mut ov) } == 0 {
        let err = unsafe { GetLastError() };
        if err != ERROR_IO_PENDING {
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        if unsafe { WaitForSingleObject(event, ms) } != WAIT_OBJECT_0 {
            unsafe {
                CancelIoEx(h, &ov);
                GetOverlappedResult(h, &ov, &mut n, 1);
            }
            return Ok(None);
        }
        if unsafe { GetOverlappedResult(h, &ov, &mut n, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(Some(n))
}

fn new_event() -> io::Result<Handle> {
    let event = unsafe { CreateEventW(null(), 1, 0, null()) };
    if event.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(Handle(event))
    }
}

/// Outcome of a command that expects an ack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ack {
    Ok(u32),
    /// Non-zero status. `0x09` = controller is in hardware mode and rejects writes.
    Rejected(u8),
    NoReply,
}

/// Write side: Bragi commands and injection. Owned by the engine thread.
pub struct Pad {
    cmd: Handle,
    /// col03 again, overlapped, to read command replies (`01 00 <opcode> <status> <value LE>`).
    replies: Handle,
    reply_event: Handle,
    ctl: Handle,
    analog_flags: [u16; 6],
    link: u8,
    /// Which `\\.\ScufOneCtl<n>` this controller injects through.
    pub ctl_path: String,
    /// Set when the controller was handed back (or is gone), so Drop does not touch it again.
    released: bool,
}

impl Pad {
    pub fn open(dev: &Found) -> io::Result<(Pad, Reader)> {
        let cmd = open(&dev.col03, GENERIC_READ | GENERIC_WRITE, 0)?;
        let replies = open(&dev.col03, GENERIC_READ, FILE_FLAG_OVERLAPPED)?;
        let input = open(&dev.col04, GENERIC_READ, FILE_FLAG_OVERLAPPED)?;
        let (ctl, ctl_path) = open_ctl(&dev.serial)?;
        let mut pad = Pad {
            cmd,
            replies,
            reply_event: new_event()?,
            ctl,
            analog_flags: [0; 6],
            link: dev.link,
            ctl_path,
            released: false,
        };
        // The driver keeps the last injection (buttons and axis locks) after a lost connection or a
        // killed app; start from a clean state so nothing stays stuck.
        pad.clear_injection();
        // Like iCUE/ZeroCue: confirm the controller accepted software mode, retrying a few times.
        let mut ok = false;
        for _ in 0..3 {
            if pad.start_session(100, 100) && pad.mode() == Some(2) {
                ok = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        if !ok {
            pad.released = true;
            return Err(io::Error::other("el control no aceptó el modo software"));
        }
        Ok((pad, Reader { input }))
    }

    /// Software mode + the rest of iCUE's session setup: rumble scales (without them the motors stay
    /// silent; the mode change resets them) and trigger backend. True if every command was acked.
    pub fn start_session(&self, rumble_l: u8, rumble_r: u8) -> bool {
        [
            self.request(SOFTWARE_MODE),
            self.set_prop(0x84, rumble_l as u32, 1),
            self.set_prop(0x85, rumble_r as u32, 1),
            self.set_prop(0xc0, 1, 1),
        ]
        .iter()
        .all(|a| matches!(a, Ack::Ok(_)))
    }

    /// Current operating mode (property 0x03): 1 = hardware, 2 = software (host), 4 = sleep.
    /// The controller drops back to 1 by itself after a reset, sleep or missed keepalives.
    pub fn mode(&self) -> Option<u32> {
        self.get_prop(0x03)
    }

    /// Discards replies nobody waited for, so the next request reads its own ack.
    fn drain(&self) {
        let mut buf = [0u8; 65];
        while let Ok(Some(_)) = read_timeout(self.replies.0, self.reply_event.0, &mut buf, 0) {}
    }

    /// Sends a command and waits (up to 300 ms; ~80 ms through the receiver) for the ack with the same opcode.
    fn request(&self, bytes: &[u8]) -> Ack {
        match self.request_raw(bytes) {
            Some(buf) if buf[3] == 0 => Ack::Ok(u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]])),
            Some(buf) => Ack::Rejected(buf[3]),
            None => Ack::NoReply,
        }
    }

    /// Like `request`, returning the whole reply (`01 <link> <opcode> <status> <data…>`).
    fn request_raw(&self, bytes: &[u8]) -> Option<[u8; 65]> {
        self.drain();
        self.command(bytes).ok()?;
        let opcode = bytes[2];
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(300);
        let mut buf = [0u8; 65];
        while std::time::Instant::now() < deadline {
            match read_timeout(self.replies.0, self.reply_event.0, &mut buf, 50) {
                Ok(Some(n)) if n >= 8 && buf[0] == 0x01 && buf[2] == opcode => return Some(buf),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// Pairing id of the controller (Bragi file 5, 8 bytes) as hex. The same over the cable and through
    /// its receiver, so it ties a receiver to the controller behind it. Uses file handle 1 (0 is the RGB).
    pub fn pairing_id(&self) -> Option<String> {
        if !matches!(self.request(&[0x02, 0x08, 0x0d, 0x01, 0x05, 0x00]), Ack::Ok(_)) {
            return None;
        }
        let size = self.request_raw(&[0x02, 0x08, 0x09, 0x01]).filter(|b| b[3] == 0);
        let data = self.request_raw(&[0x02, 0x08, 0x08, 0x01]).filter(|b| b[3] == 0);
        let _ = self.request(&[0x02, 0x08, 0x05, 0x01, 0x01]);
        let len = u16::from_le_bytes([size?[6], size?[7]]) as usize;
        let data = data?;
        let id = data.get(4..4 + len)?;
        (len > 0 && id.iter().any(|&b| b != 0)).then(|| id.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// `02 08 01 <prop> 00 <value LE, width bytes>`
    pub fn set_prop(&self, prop: u8, value: u32, width: usize) -> Ack {
        let mut b = vec![0x02, 0x08, 0x01, prop, 0x00];
        b.extend_from_slice(&value.to_le_bytes()[..width.min(4)]);
        self.request(&b)
    }

    /// Reads a property; `None` if unsupported, rejected or no reply.
    pub fn get_prop(&self, prop: u8) -> Option<u32> {
        match self.request(&[0x02, 0x08, 0x02, prop]) {
            Ack::Ok(v) => Some(v),
            _ => None,
        }
    }

    /// Uniform color of the light bar (the bar has 9 LEDs; the firmware only takes one color).
    /// The frame is a write to file handle 0, which must hold the RealTimeRgbLightings file
    /// (FileId 1); if the write is not acked, (re)open it like iCUE does and retry.
    pub fn set_color(&self, rgb: [u8; 3]) -> Ack {
        let b = color_frame(rgb);
        if let ack @ Ack::Ok(_) = self.request(&b) {
            return ack;
        }
        let _ = self.request(&[0x02, 0x08, 0x05, 0x01, 0x00]);
        let _ = self.request(&[0x02, 0x08, 0x0d, 0x00, 0x01]);
        self.request(&b)
    }

    /// Color frame without waiting for the ack, for effects streamed many times a second (an ack
    /// through the receiver takes ~80 ms). Needs the RGB file already open by `set_color`.
    pub fn set_color_fast(&self, rgb: [u8; 3]) {
        let _ = self.command(&color_frame(rgb));
    }

    fn command(&self, bytes: &[u8]) -> io::Result<()> {
        let mut buf = [0u8; 64];
        buf[..bytes.len()].copy_from_slice(bytes);
        // Commands are written with the wired link byte; use this controller's (0x09 = receiver).
        buf[1] = self.link;
        write(&self.cmd, &buf)
    }

    /// Keepalive with ack: `Rejected` means the controller fell back to hardware mode.
    pub fn keepalive(&self) -> Ack {
        self.request(KEEPALIVE)
    }

    /// Hands the controller back to hardware mode (forced drop for the stress test).
    pub fn force_hardware_mode(&self) -> Ack {
        self.request(HARDWARE_MODE)
    }

    fn ctl_write(&self, data: &[u8]) -> io::Result<()> {
        let mut out = [0u8; 64];
        let mut n = 0u32;
        unsafe {
            DeviceIoControl(
                self.ctl.0,
                IOCTL_INJECT,
                null(),
                0,
                out.as_mut_ptr() as *mut c_void,
                64,
                &mut n,
                null_mut(),
            )
        };
        write(&self.ctl, data)
    }

    /// Sends the injected state. Buttons are OR'ed with the physical ones by the driver;
    /// axes set in `out` replace the physical ones while their override flag is on.
    pub fn send(&mut self, out: &Output) -> io::Result<()> {
        let axes = [
            out.lx.is_some(),
            out.ly.is_some(),
            out.rx.is_some(),
            out.ry.is_some(),
            out.lt.is_some(),
            out.rt.is_some(),
        ];
        let flags = axes.map(|on| on as u16);
        if flags != self.analog_flags {
            let mut buf = [0u8; 12];
            for (i, f) in flags.iter().enumerate() {
                buf[i * 2..i * 2 + 2].copy_from_slice(&f.to_le_bytes());
            }
            self.ctl_write(&buf)?;
            self.analog_flags = flags;
        }
        let mut r = [0u8; 20];
        r[2..4].copy_from_slice(&out.buttons.to_le_bytes());
        r[4] = out.lt.unwrap_or(0);
        r[5] = out.rt.unwrap_or(0);
        for (i, v) in [out.lx, out.ly, out.rx, out.ry].iter().enumerate() {
            r[6 + i * 2..8 + i * 2].copy_from_slice(&v.unwrap_or(0).to_le_bytes());
        }
        self.ctl_write(&r)
    }

    /// Clears injection and hands the paddles back to the controller firmware.
    pub fn release(self) {
        // Drop does the work.
    }

    /// The connection failed: skip the hardware-mode command, but still try to clear the injection in
    /// case the controller is actually there (errors are ignored if it is gone).
    pub fn forget(mut self) {
        self.clear_injection();
        self.released = true;
    }

    /// No injected buttons and no axis locks (the driver passes the physical sticks/triggers through).
    fn clear_injection(&mut self) {
        let _ = self.ctl_write(&[0u8; 12]);
        let _ = self.ctl_write(&[0u8; 20]);
        self.analog_flags = [0; 6];
    }
}

impl Drop for Pad {
    /// Whatever way the connection ends (normal exit, error, panic unwinding), give the paddles back.
    fn drop(&mut self) {
        if !self.released {
            self.released = true;
            self.clear_injection();
            let _ = self.command(HARDWARE_MODE);
        }
    }
}

/// Repeatedly forces the controller out of software mode (and every 10 rounds reopens all handles)
/// and checks it always comes back, reconnecting from scratch like the engine does when the
/// controller stops answering. Returns (rounds, unrecovered failures, reconnections needed).
pub fn stress(rounds: u32, log: impl Fn(&str)) -> (u32, u32, u32) {
    let reopen = |log: &dyn Fn(&str), i: u32| -> Option<Pad> {
        let t0 = std::time::Instant::now();
        while t0.elapsed() < std::time::Duration::from_secs(10) {
            if let Some(dev) = discover().into_iter().next()
                && let Ok((p, _)) = Pad::open(&dev)
            {
                return Some(p);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        log(&format!("stress {i}: no se pudo reconectar en 10 s"));
        None
    };
    let (mut failures, mut reconnects) = (0, 0);
    let Some(mut pad) = reopen(&log, 0) else {
        return (0, 1, 0);
    };
    for i in 1..=rounds {
        if i % 10 == 0 {
            drop(pad);
            match reopen(&log, i) {
                Some(p) => pad = p,
                None => return (i, failures + 1, reconnects),
            }
        }
        let _ = pad.force_hardware_mode();
        let dropped = pad.keepalive() != Ack::Ok(0) || pad.mode() != Some(2);
        let mut recovered = (0..3).any(|_| pad.start_session(100, 100) && pad.mode() == Some(2));
        if !recovered {
            // Same as the engine: rebuild the connection from scratch.
            reconnects += 1;
            pad.forget();
            match reopen(&log, i) {
                Some(p) => {
                    pad = p;
                    recovered = true;
                    log(&format!("stress {i}: recuperado reconectando"));
                }
                None => return (i, failures + 1, reconnects),
            }
        }
        if !dropped || !recovered {
            failures += 1;
            log(&format!("stress {i}: caída detectada={dropped} recuperado={recovered}"));
        }
        // Real drops are rare; pace the rounds a little so the test stays realistic.
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    (rounds, failures, reconnects)
}

/// Read side: extra-button reports from col04 (overlapped, so it can be stopped).
pub struct Reader {
    input: Handle,
}

impl Reader {
    /// Blocks reading reports and calls `on_bits` with `byte5 | byte6 << 8` on each one.
    /// Returns when `stop` is set or the device is lost.
    pub fn run(self, stop: Arc<AtomicBool>, mut on_bits: impl FnMut(u16)) -> io::Result<()> {
        let event = new_event()?;
        let mut buf = [0u8; 65];
        loop {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            // The HID driver buffers reports, so cancelling a timed-out read loses nothing.
            let Some(n) = read_timeout(self.input.0, event.0, &mut buf, 100)? else {
                continue;
            };
            if n > 6 && buf[0] == 0x03 && buf[2] == 0x02 {
                on_bits(buf[5] as u16 | (buf[6] as u16) << 8);
            }
        }
    }
}

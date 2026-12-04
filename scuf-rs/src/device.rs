//! Talks to the SCUF Envision Pro (wired, PID 0x434D) through its own driver. See HALLAZGOS.md.
//! col03 (HID 0xFF42): Bragi commands. col04: extra buttons in software mode. \\.\ScufOneCtl0: injection.

use crate::config::Output;
use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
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

const DEVICE: &str = "vid_2e95&pid_434d&mi_04";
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

fn find(col: &str) -> Option<String> {
    let tag = format!("&{col}#");
    hid_paths().into_iter().find(|p| {
        let l = p.to_ascii_lowercase();
        l.contains(DEVICE) && l.contains(&tag)
    })
}

pub fn is_present() -> bool {
    find("col04").is_some()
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
    /// Set when the controller was handed back (or is gone), so Drop does not touch it again.
    released: bool,
}

impl Pad {
    pub fn open() -> io::Result<(Pad, Reader)> {
        let missing = || io::Error::new(io::ErrorKind::NotFound, "control no encontrado");
        let col03 = find("col03").ok_or_else(missing)?;
        let cmd = open(&col03, GENERIC_READ | GENERIC_WRITE, 0)?;
        let replies = open(&col03, GENERIC_READ, FILE_FLAG_OVERLAPPED)?;
        let input = open(&find("col04").ok_or_else(missing)?, GENERIC_READ, FILE_FLAG_OVERLAPPED)?;
        let ctl = open(r"\\.\ScufOneCtl0", GENERIC_READ | GENERIC_WRITE, 0)?;
        let mut pad = Pad {
            cmd,
            replies,
            reply_event: new_event()?,
            ctl,
            analog_flags: [0; 6],
            released: false,
        };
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

    /// Sends a command and waits (up to 150 ms) for the ack with the same opcode.
    fn request(&self, bytes: &[u8]) -> Ack {
        self.drain();
        if self.command(bytes).is_err() {
            return Ack::NoReply;
        }
        let opcode = bytes[2];
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(150);
        let mut buf = [0u8; 65];
        while std::time::Instant::now() < deadline {
            match read_timeout(self.replies.0, self.reply_event.0, &mut buf, 50) {
                Ok(Some(n)) if n >= 4 && buf[0] == 0x01 && buf[2] == opcode => {
                    let value = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
                    return if buf[3] == 0 {
                        Ack::Ok(value)
                    } else {
                        Ack::Rejected(buf[3])
                    };
                }
                Ok(_) => {}
                Err(_) => return Ack::NoReply,
            }
        }
        Ack::NoReply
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
    pub fn set_color(&self, rgb: [u8; 3]) -> io::Result<()> {
        let mut b = vec![0x02, 0x08, 0x06, 0x00, 0x1b, 0x00, 0x00, 0x00];
        for c in rgb {
            b.extend(std::iter::repeat_n(c, 9));
        }
        self.command(&b)
    }

    fn command(&self, bytes: &[u8]) -> io::Result<()> {
        let mut buf = [0u8; 64];
        buf[..bytes.len()].copy_from_slice(bytes);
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

    /// The controller is gone: do not try to talk to it on drop.
    pub fn forget(mut self) {
        self.released = true;
    }
}

impl Drop for Pad {
    /// Whatever way the connection ends (normal exit, error, panic unwinding), give the paddles back.
    fn drop(&mut self) {
        if !self.released {
            self.released = true;
            let analog_off = [0u8; 12];
            let _ = self.ctl_write(&analog_off);
            let _ = self.ctl_write(&[0u8; 20]);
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
            if let Ok((p, _)) = Pad::open() {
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

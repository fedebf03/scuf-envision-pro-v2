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

/// Write side: Bragi commands and injection. Owned by the engine thread.
pub struct Pad {
    cmd: Handle,
    /// col03 again, overlapped, to read command replies (`01 00 <opcode> <status> <value LE>`).
    replies: Handle,
    reply_event: Handle,
    ctl: Handle,
    analog_flags: [u16; 6],
}

impl Pad {
    pub fn open() -> io::Result<(Pad, Reader)> {
        let missing = || io::Error::new(io::ErrorKind::NotFound, "control no encontrado");
        let col03 = find("col03").ok_or_else(missing)?;
        let cmd = open(&col03, GENERIC_READ | GENERIC_WRITE, 0)?;
        let replies = open(&col03, GENERIC_READ, FILE_FLAG_OVERLAPPED)?;
        let input = open(&find("col04").ok_or_else(missing)?, GENERIC_READ, FILE_FLAG_OVERLAPPED)?;
        let ctl = open(r"\\.\ScufOneCtl0", GENERIC_READ | GENERIC_WRITE, 0)?;
        let pad = Pad {
            cmd,
            replies,
            reply_event: new_event()?,
            ctl,
            analog_flags: [0; 6],
        };
        // Like iCUE/ZeroCue: confirm the controller accepted software mode, retrying a few times.
        let mut ok = false;
        for _ in 0..3 {
            pad.start_session(100, 100)?;
            if pad.mode() == Some(2) {
                ok = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        if !ok {
            return Err(io::Error::other("el control no aceptó el modo software"));
        }
        Ok((pad, Reader { input }))
    }

    /// Software mode + the rest of iCUE's session setup: rumble scales (without them the motors stay
    /// silent; the mode change resets them) and trigger backend.
    pub fn start_session(&self, rumble_l: u8, rumble_r: u8) -> io::Result<()> {
        self.command(SOFTWARE_MODE)?;
        self.set_prop(0x84, rumble_l as u32, 1)?;
        self.set_prop(0x85, rumble_r as u32, 1)?;
        self.set_prop(0xc0, 1, 1)
    }

    /// Current operating mode (property 0x03): 1 = hardware, 2 = software (host), 4 = sleep.
    /// The controller drops back to 1 by itself after a reset, sleep or missed keepalives.
    pub fn mode(&self) -> Option<u32> {
        self.get_prop(0x03)
    }

    /// `02 08 01 <prop> 00 <value LE, width bytes>`
    pub fn set_prop(&self, prop: u8, value: u32, width: usize) -> io::Result<()> {
        let mut b = vec![0x02, 0x08, 0x01, prop, 0x00];
        b.extend_from_slice(&value.to_le_bytes()[..width.min(4)]);
        self.command(&b)
    }

    /// Reads a property; `None` if unsupported or no reply within 300 ms.
    pub fn get_prop(&self, prop: u8) -> Option<u32> {
        self.command(&[0x02, 0x08, 0x02, prop]).ok()?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(300);
        let mut buf = [0u8; 65];
        while std::time::Instant::now() < deadline {
            let n = read_timeout(self.replies.0, self.reply_event.0, &mut buf, 100).ok()??;
            if n >= 8 && buf[0] == 0x01 && buf[2] == 0x02 {
                return (buf[3] == 0).then(|| u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]));
            }
        }
        None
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

    pub fn keepalive(&self) -> io::Result<()> {
        self.command(KEEPALIVE)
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
    pub fn release(mut self) {
        let _ = self.send(&Output::default());
        let _ = self.command(HARDWARE_MODE);
    }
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

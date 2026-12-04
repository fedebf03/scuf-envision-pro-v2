//! Windows "USB selective suspend" setting of the active power plan. When enabled, Windows can suspend
//! the controller's port, which resets it to hardware mode.

use std::os::windows::process::CommandExt;
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};

const SUBGROUP: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
const SETTING: &str = "48e6b7a6-50f5-4782-a5d4-53bb8f07e226";
const SCHEMES: &str = r"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn reg_string(key: &str, value: &str) -> Option<String> {
    let mut buf = [0u16; 128];
    let mut size = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    (rc == 0).then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

fn reg_dword(key: &str, value: &str) -> Option<u32> {
    let mut v = 0u32;
    let mut size = 4u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut v as *mut u32 as *mut _,
            &mut size,
        )
    };
    (rc == 0).then_some(v)
}

/// True if selective suspend is on (plugged in) for the active plan. Windows' default is on.
pub fn usb_suspend_enabled() -> bool {
    let Some(scheme) = reg_string(SCHEMES, "ActivePowerScheme") else {
        return true;
    };
    reg_dword(&format!(r"{SCHEMES}\{scheme}\{SUBGROUP}\{SETTING}"), "ACSettingIndex").is_none_or(|v| v != 0)
}

/// Turns selective suspend off in the active plan (same as the powercfg commands in INSTALAR.md).
pub fn disable_usb_suspend() -> bool {
    let run = |args: &[&str]| {
        std::process::Command::new("powercfg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success())
    };
    run(&["/setacvalueindex", "SCHEME_CURRENT", SUBGROUP, SETTING, "0"])
        && run(&["/setdcvalueindex", "SCHEME_CURRENT", SUBGROUP, SETTING, "0"])
        && run(&["/setactive", "SCHEME_CURRENT"])
}

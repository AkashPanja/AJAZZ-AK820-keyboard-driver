//! Small Win32 helpers: single instance, "show window" signal between
//! instances, start-with-Windows, and detection of the original driver.

use std::{ffi::OsStr, os::windows::ffi::OsStrExt};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0},
    System::{Diagnostics::ToolHelp::*, Threading::*},
};

fn wide(s: &str) -> Vec<u16> { OsStr::new(s).encode_wide().chain(Some(0)).collect() }

const MUTEX: &str = "Local\\AK820Control.SingleInstance";
const SHOW_EVENT: &str = "Local\\AK820Control.Show";

pub struct Instance(#[allow(dead_code)] HANDLE);
// SAFETY: a mutex handle may be used from any thread.
unsafe impl Send for Instance {}

/// Returns None when another instance is already running (that instance is
/// asked to show its window).
pub fn single_instance() -> Option<Instance> {
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 1, wide(MUTEX).as_ptr());
        if h.is_null() { return None; }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            let e = OpenEventW(EVENT_MODIFY_STATE, 0, wide(SHOW_EVENT).as_ptr());
            if !e.is_null() { SetEvent(e); CloseHandle(e); }
            return None;
        }
        Some(Instance(h))
    }
}

/// Calls `f` every time a second instance asks this one to show itself.
pub fn on_show_request(f: impl Fn() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let e = CreateEventW(std::ptr::null(), 0, 0, wide(SHOW_EVENT).as_ptr());
        if e.is_null() { return; }
        while WaitForSingleObject(e, INFINITE) == WAIT_OBJECT_0 { f(); }
    });
}

/// True if the original AJAZZ driver (DeviceDriver.exe) is running; both
/// programs writing to the keyboard at once would interleave commands.
pub fn original_driver_running() -> bool {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 { return false; }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let len = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                if String::from_utf16_lossy(&pe.szExeFile[..len]).eq_ignore_ascii_case("DeviceDriver.exe") { found = true; break; }
                if Process32NextW(snap, &mut pe) == 0 { break; }
            }
        }
        CloseHandle(snap);
        found
    }
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "AK820Control";

pub fn set_autostart(on: bool) -> std::io::Result<()> {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (key, _) = hk.create_subkey(RUN_KEY)?;
    if on {
        let exe = std::env::current_exe()?;
        key.set_value(RUN_VALUE, &format!("\"{}\" --autostart", exe.display()))
    } else {
        match key.delete_value(RUN_VALUE) { Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()), r => r }
    }
}

pub fn autostart_enabled() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY).and_then(|k| k.get_value::<String, _>(RUN_VALUE)).is_ok()
}

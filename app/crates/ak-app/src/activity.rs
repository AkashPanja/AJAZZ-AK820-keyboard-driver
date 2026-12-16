//! Detects keyboard activity from the AK820 through Windows Raw Input. Only
//! the fact *that* the AJAZZ keyboard sent input is used (to notice that it
//! was switched back on); which key was pressed is never read or stored.

use std::{collections::HashMap, sync::{mpsc::Sender, Mutex, OnceLock}, time::Instant};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::*, WindowsAndMessaging::*},
};

static SINK: OnceLock<Mutex<(Sender<Instant>, HashMap<isize, bool>)>> = OnceLock::new();

fn is_ajazz(h: HANDLE) -> bool {
    unsafe {
        let mut n: u32 = 0;
        GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, std::ptr::null_mut(), &mut n);
        if n == 0 { return false; }
        let mut buf = vec![0u16; n as usize + 1];
        GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, buf.as_mut_ptr().cast(), &mut n);
        String::from_utf16_lossy(&buf).to_ascii_uppercase().contains("VID_1A2C")
    }
}
use windows_sys::Win32::Foundation::HANDLE;

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        let mut hdr: RAWINPUTHEADER = std::mem::zeroed();
        let mut sz = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        if GetRawInputData(lp as HRAWINPUT, RID_HEADER, (&mut hdr as *mut RAWINPUTHEADER).cast(), &mut sz, sz) != u32::MAX {
            if let Some(m) = SINK.get() {
                let mut g = m.lock().unwrap();
                let key = hdr.hDevice as isize;
                let ours = *g.1.entry(key).or_insert_with(|| !hdr.hDevice.is_null() && is_ajazz(hdr.hDevice));
                if ours { let _ = g.0.send(Instant::now()); }
            }
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Start the watcher thread; every AJAZZ keyboard report sends a timestamp.
pub fn start(tx: Sender<Instant>) {
    if SINK.set(Mutex::new((tx, HashMap::new()))).is_err() { return; }
    std::thread::spawn(|| unsafe {
        let class: Vec<u16> = "AK820ControlRawInput\0".encode_utf16().collect();
        let hinst = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), hinst, std::ptr::null());
        if hwnd.is_null() { log::error!("raw input window failed"); return; }
        // Raw input registration is per process and per usage: the UI toolkit
        // (winit) registers the keyboard usage for its own window, which takes
        // the registration away from this one. Check every 2 s and take it back.
        // The UI does not use raw keyboard input (it uses WM_KEYDOWN).
        let register = || {
            let rid = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
            RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) != 0
        };
        let ours = || {
            let mut n: u32 = 0;
            let sz = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
            GetRegisteredRawInputDevices(std::ptr::null_mut(), &mut n, sz);
            let mut v: Vec<RAWINPUTDEVICE> = vec![std::mem::zeroed(); n as usize];
            if n > 0 && GetRegisteredRawInputDevices(v.as_mut_ptr(), &mut n, sz) == u32::MAX { return false; }
            v.iter().any(|d| d.usUsagePage == 1 && d.usUsage == 6 && d.hwndTarget == hwnd && d.dwFlags & RIDEV_INPUTSINK != 0)
        };
        if !register() { log::error!("RegisterRawInputDevices failed"); }
        SetTimer(hwnd, 1, 2000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER && !ours() {
                let ok = register();
                log::info!("raw keyboard input registration was taken over; re-registered: {ok}");
            }
            DispatchMessageW(&msg);
        }
    });
}

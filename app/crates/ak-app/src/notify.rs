//! Windows toast notifications. An unpackaged app needs its AppUserModelID
//! registered (HKCU\Software\Classes\AppUserModelId) for toasts to show
//! under its own name and icon.
use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

pub const AUMID: &str = "AJAZZ.AK820Control";

pub fn register() {
    let icon = crate::config::dir().join("icon.png");
    let _ = std::fs::create_dir_all(crate::config::dir());
    if !icon.exists() { let _ = std::fs::write(&icon, include_bytes!("../ui/icon.png")); }
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    if let Ok((k, _)) = hk.create_subkey(format!(r"Software\Classes\AppUserModelId\{AUMID}")) {
        let _ = k.set_value("DisplayName", &"AK820 Control");
        let _ = k.set_value("IconUri", &icon.display().to_string());
    }
    let w: Vec<u16> = AUMID.encode_utf16().chain(Some(0)).collect();
    unsafe { SetCurrentProcessExplicitAppUserModelID(w.as_ptr()); }
}

pub fn show(title: &str, body: &str) -> Result<(), String> {
    tauri_winrt_notification::Toast::new(AUMID).title(title).text1(body).show().map_err(|e| e.to_string())
}

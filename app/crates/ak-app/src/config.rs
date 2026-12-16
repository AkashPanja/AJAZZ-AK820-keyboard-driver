//! Profiles and app settings, stored as JSON in %APPDATA%\AK820Control.
//! Writes are atomic (temp file + flush + rename) and the previous good file
//! is kept as config.json.bak, which is used if the main file is unreadable.

use ak_protocol::{gradient::Gradient, LedFrame, LightSettings, Rgb, LED_SLOTS};
use ak_device::Connection;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LightingKind { #[default] Effect, Custom, Gradient }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effect { pub mode: u8, pub brightness: u8, pub speed: u8, pub direction: u8, pub colour_index: u8 }
impl Default for Effect { fn default() -> Self { Effect { mode: 1, brightness: 5, speed: 4, direction: 0, colour_index: 7 } } }
impl Effect {
    pub fn settings(&self) -> LightSettings {
        LightSettings { mode: self.mode, brightness: self.brightness, speed: self.speed, direction: self.direction, colour_index: self.colour_index }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lighting {
    pub kind: LightingKind,
    pub effect: Effect,
    /// Per-LED-slot colours for custom mode, indexed by LED slot.
    pub custom: Vec<Rgb>,
    pub gradient: Gradient,
}
impl Default for Lighting {
    fn default() -> Self { Lighting { kind: LightingKind::Effect, effect: Effect::default(), custom: vec![Rgb::new(255, 255, 255); LED_SLOTS], gradient: Gradient::default() } }
}
impl Lighting {
    pub fn custom_frame(&self) -> LedFrame {
        let mut f = LedFrame::default();
        for (i, c) in self.custom.iter().take(LED_SLOTS).enumerate() { f.0[i] = *c; }
        f
    }
    /// Frame to upload when the lighting is per-key (custom or gradient).
    pub fn frame(&self) -> Option<LedFrame> {
        match self.kind {
            LightingKind::Effect => None,
            LightingKind::Custom => Some(self.custom_frame()),
            LightingKind::Gradient => Some(ak_protocol::gradient::render(&self.gradient)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct KeyboardSettings {
    /// None = leave the keyboard's own setting untouched.
    pub sleep: Option<u8>,
    pub response: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile { pub name: String, pub lighting: Lighting, #[serde(default)] pub keyboard: KeyboardSettings }
impl Profile { pub fn new(name: &str) -> Self { Profile { name: name.into(), lighting: Lighting::default(), keyboard: Default::default() } } }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme { #[default] System, Light, Dark }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: Theme,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    /// Re-send per-key lighting on the first keypress after this many seconds
    /// without input (the receiver does not report keyboard power-on). 0 = off.
    pub restore_after_idle_secs: u32,
    /// Windows notification while the battery is below `battery_threshold` %.
    pub battery_alert: bool,
    pub battery_threshold: u8,
    /// Repeat the notification this often while the battery stays low.
    pub battery_alert_minutes: u32,
}
impl Default for AppSettings {
    fn default() -> Self { AppSettings { theme: Theme::System, start_with_windows: false, start_minimized: true, close_to_tray: true, restore_after_idle_secs: 20, battery_alert: true, battery_threshold: 20, battery_alert_minutes: 30 } }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    pub app: AppSettings,
    pub profiles: Vec<Profile>,
    /// Index into `profiles` used for each connection mode.
    pub profile_usb: usize,
    pub profile_dongle: usize,
}
impl Default for Config {
    fn default() -> Self { Config { version: FORMAT_VERSION, app: Default::default(), profiles: vec![Profile::new("Default")], profile_usb: 0, profile_dongle: 0 } }
}

impl Config {
    pub fn profile_index_for(&self, c: Connection) -> usize {
        let i = match c { Connection::Usb => self.profile_usb, Connection::Dongle => self.profile_dongle };
        i.min(self.profiles.len().saturating_sub(1))
    }
    pub fn profile_for(&self, c: Connection) -> &Profile { &self.profiles[self.profile_index_for(c)] }
    pub fn sanitize(&mut self) {
        if self.profiles.is_empty() { self.profiles.push(Profile::new("Default")); }
        let n = self.profiles.len();
        self.profile_usb = self.profile_usb.min(n - 1);
        self.profile_dongle = self.profile_dongle.min(n - 1);
        for p in &mut self.profiles {
            p.lighting.custom.resize(LED_SLOTS, Rgb::BLACK);
            let e = &mut p.lighting.effect;
            if ak_protocol::effect(e.mode).is_none() { *e = Effect::default(); }
            e.brightness = e.brightness.clamp(1, 5); e.speed = e.speed.clamp(1, 5);
            e.direction = e.direction.min(1); e.colour_index = e.colour_index.min(7);
        }
    }
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("AK820Control")
}
fn path() -> PathBuf { dir().join("config.json") }

/// Load the config, falling back to the backup and then to defaults. The
/// returned string describes any recovery so the UI can show it.
pub fn load() -> (Config, Option<String>) {
    let read = |p: PathBuf| -> Option<Config> { serde_json::from_slice(&fs::read(p).ok()?).ok() };
    if let Some(mut c) = read(path()) { c.sanitize(); return (c, None); }
    let main_exists = path().exists();
    if let Some(mut c) = read(path().with_extension("json.bak")) {
        c.sanitize();
        return (c, Some("Settings file was unreadable; restored from the backup copy.".into()));
    }
    (Config::default(), main_exists.then(|| "Settings file was unreadable and no backup was usable; defaults loaded.".into()))
}

pub fn save(c: &Config) -> std::io::Result<()> {
    save_to(&dir(), c)
}

pub fn save_to(d: &std::path::Path, c: &Config) -> std::io::Result<()> {
    fs::create_dir_all(d)?;
    let main = d.join("config.json");
    let tmp = d.join("config.json.tmp");
    let data = serde_json::to_vec_pretty(c).map_err(std::io::Error::other)?;
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&data)?;
        f.sync_all()?;
    }
    // verify what hit the disk before replacing the good copy
    let back: Config = serde_json::from_slice(&fs::read(&tmp)?).map_err(std::io::Error::other)?;
    if &back != c { return Err(std::io::Error::other("settings verification failed")); }
    if main.exists() { let _ = fs::copy(&main, d.join("config.json.bak")); }
    fs::rename(&tmp, &main)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn roundtrip_atomic() {
        let d = std::env::temp_dir().join(format!("akcfg-{}", std::process::id()));
        let mut c = Config::default();
        c.profiles[0].lighting.kind = LightingKind::Gradient;
        save_to(&d, &c).unwrap();
        c.profiles.push(Profile::new("Two"));
        save_to(&d, &c).unwrap();
        let back: Config = serde_json::from_slice(&fs::read(d.join("config.json")).unwrap()).unwrap();
        assert_eq!(back, c);
        let bak: Config = serde_json::from_slice(&fs::read(d.join("config.json.bak")).unwrap()).unwrap();
        assert_eq!(bak.profiles.len(), 1);
        assert!(!d.join("config.json.tmp").exists());
        fs::remove_dir_all(d).unwrap();
    }
}

pub fn exists() -> bool { path().exists() }

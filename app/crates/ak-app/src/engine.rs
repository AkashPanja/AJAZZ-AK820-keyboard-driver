//! Device worker: owns all HID communication (one thread, so commands never
//! interleave), watches for the keyboard appearing / changing connection, and
//! re-applies the profile for the current connection whenever the keyboard
//! may have lost its lighting.
//!
//! Why re-applying is needed (docs/03): the AK820 keeps onboard effects across
//! power-off, but per-key custom colours are lost on power-off and on a
//! connection-mode switch, and no command can read the lighting back.

use crate::config::{Config, KeyboardSettings, Lighting};
use ak_device::{Connection, DeviceInfo, Keyboard};
use ak_protocol as p;
use std::{sync::mpsc::{Receiver, Sender, RecvTimeoutError}, time::{Duration, Instant}};

pub enum Cmd {
    /// Show and keep this lighting (the UI saves it to the profile first).
    ApplyLighting(Lighting),
    ApplyKeyboard(KeyboardSettings),
    /// Re-send the whole profile for the current connection.
    Restore(&'static str),
    Config(Config),
    Quit,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub device: Option<DeviceInfo>,
    pub battery: Option<u8>,
    pub link: Option<u8>,
    pub paused: Option<String>,
}

pub enum Event {
    State(State),
    /// Outcome of an apply/restore, written for the user.
    Outcome { ok: bool, text: String },
}

pub struct Engine {
    cfg: Config,
    api: Option<hidapi::HidApi>,
    kb: Option<Keyboard>,
    state: State,
    emit: Box<dyn Fn(Event) + Send>,
    last_activity: Option<Instant>,
    last_restore: Option<Instant>,
    last_battery_alert: Option<Instant>,
}

fn describe(c: Connection) -> &'static str {
    match c {
        Connection::Usb => "the keyboard answered a status check afterwards",
        Connection::Dongle => "the receiver answered a status check afterwards",
    }
}

impl Engine {
    pub fn run(cfg: Config, rx: Receiver<Cmd>, activity: Receiver<Instant>, emit: Box<dyn Fn(Event) + Send>) {
        let mut e = Engine { cfg, api: None, kb: None, state: State::default(), emit, last_activity: None, last_restore: None, last_battery_alert: None };
        let (mut next_scan, mut next_status, mut next_conflict) = (Instant::now(), Instant::now(), Instant::now());
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Cmd::Config(c)) => e.cfg = c,
                Ok(Cmd::ApplyLighting(l)) => e.apply_lighting(&l, "Lighting"),
                Ok(Cmd::ApplyKeyboard(k)) => e.apply_keyboard(&k, true),
                Ok(Cmd::Restore(why)) => e.restore(why),
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            if now >= next_conflict {
                next_conflict = now + Duration::from_secs(3);
                e.check_conflict();
            }
            if e.state.paused.is_some() { continue; }
            if now >= next_scan {
                next_scan = now + Duration::from_millis(1500);
                e.scan();
            }
            e.check_activity(&activity);
            if now >= next_status && e.kb.is_some() {
                next_status = now + Duration::from_secs(10);
                e.poll_status();
            }
        }
    }

    fn publish(&self) { (self.emit)(Event::State(self.state.clone())) }
    fn outcome(&self, ok: bool, text: String) {
        if ok { log::info!("{text}") } else { log::warn!("{text}") }
        (self.emit)(Event::Outcome { ok, text })
    }

    fn check_conflict(&mut self) {
        let running = crate::winutil::original_driver_running();
        let was = self.state.paused.is_some();
        if running && !was {
            self.kb = None;
            self.state = State { paused: Some("The original AJAZZ driver is running. AK820 Control has stopped talking to the keyboard so the two programs do not send conflicting commands. Close the AJAZZ driver (also from the tray) to continue.".into()), ..State::default() };
            self.publish();
        } else if !running && was {
            self.state.paused = None;
            self.publish();
            self.scan();
        }
    }

    fn scan(&mut self) {
        let api = match &mut self.api {
            Some(a) => { let _ = a.refresh_devices(); a }
            None => match hidapi::HidApi::new() { Ok(a) => self.api.insert(a), Err(e) => { log::error!("hidapi: {e}"); return; } },
        };
        let found = ak_device::find(api);
        let current = self.kb.as_ref().map(|k| k.info.clone());
        if found == current { return; }
        self.kb = None;
        self.state.battery = None;
        self.state.link = None;
        self.state.device = found.clone();
        if let Some(info) = found {
            match Keyboard::open(api, info.clone()) {
                Ok(kb) => {
                    log::info!("connected: {} ({:?})", info.connection, info.path);
                    self.kb = Some(kb);
                    self.publish();
                    self.restore(match info.connection { Connection::Usb => "Keyboard connected by USB cable", Connection::Dongle => "2.4 GHz receiver connected" });
                }
                Err(e) => { self.state.device = None; self.outcome(false, format!("Found the keyboard but could not open it: {e}")); }
            }
        } else {
            log::info!("keyboard command interface gone");
        }
        self.publish();
    }

    fn poll_status(&mut self) {
        let Some(kb) = &self.kb else { return };
        match kb.status() {
            Ok(s) => {
                if self.state.battery != Some(s.battery) || self.state.link != Some(s.link) {
                    self.state.battery = Some(s.battery);
                    self.state.link = Some(s.link);
                    self.publish();
                }
                self.check_battery();
            }
            Err(ak_device::Error::NoReply) => {}
            Err(e) => { log::warn!("status failed: {e}; reopening"); self.kb = None; self.state.device = None; self.publish(); }
        }
    }

    /// Low-battery reminder: notify when below the threshold, then repeat
    /// every `battery_alert_minutes` while it stays low.
    fn check_battery(&mut self) {
        let a = &self.cfg.app;
        let Some(b) = self.state.battery else { return };
        if !a.battery_alert || b >= a.battery_threshold { if b >= a.battery_threshold { self.last_battery_alert = None; } return; }
        let every = Duration::from_secs(a.battery_alert_minutes.max(1) as u64 * 60);
        if self.last_battery_alert.is_some_and(|t| t.elapsed() < every) { return; }
        self.last_battery_alert = Some(Instant::now());
        let body = format!("Battery is at {b} % (below your {} % threshold). Connect the USB cable to charge.", a.battery_threshold);
        match crate::notify::show("AJAZZ AK820: battery low", &body) {
            Ok(()) => log::info!("battery notification shown ({b} %)"),
            Err(e) => log::warn!("battery notification failed: {e}"),
        }
    }

    /// The receiver never reports the keyboard being switched on, so the first
    /// AJAZZ keystroke after an idle gap is treated as "may have been off".
    fn check_activity(&mut self, activity: &Receiver<Instant>) {
        let mut newest = None;
        while let Ok(t) = activity.try_recv() { newest.get_or_insert(t); }
        let Some(t) = newest else { return };
        let idle = self.cfg.app.restore_after_idle_secs;
        let prev = self.last_activity.replace(t);
        if let Some(g) = prev.map(|p| t.duration_since(p)).filter(|g| g.as_secs() >= 5) {
            log::info!("AJAZZ keyboard input after a {} s pause", g.as_secs());
        } else if prev.is_none() {
            log::info!("first AJAZZ keyboard input seen since start");
        }
        let Some(kb) = &self.kb else { return };
        if idle == 0 || kb.info.connection != Connection::Dongle { return; }
        let per_key = self.cfg.profile_for(kb.info.connection).lighting.frame().is_some();
        let gap = prev.map(|p| t.duration_since(p));
        if per_key && gap.is_some_and(|g| g >= Duration::from_secs(idle as u64)) {
            self.restore_lighting_only("First keypress after the keyboard was idle");
        }
    }

    fn restore(&mut self, why: &'static str) {
        let Some(kb) = &self.kb else { return };
        let prof = self.cfg.profile_for(kb.info.connection).clone();
        self.apply_keyboard(&prof.keyboard, false);
        self.apply_lighting(&prof.lighting, why);
    }

    fn restore_lighting_only(&mut self, why: &'static str) {
        if self.last_restore.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) { return; }
        let Some(kb) = &self.kb else { return };
        let l = self.cfg.profile_for(kb.info.connection).lighting.clone();
        self.apply_lighting(&l, why);
    }

    fn apply_lighting(&mut self, l: &Lighting, why: &str) {
        let Some(kb) = &self.kb else {
            self.outcome(false, format!("{why}: saved, but not sent — keyboard not connected. It will be applied when the keyboard connects."));
            return;
        };
        let conn = kb.info.connection;
        let res = match l.frame() {
            None => kb.apply_effect(&l.effect.settings()),
            Some(f) => kb.apply_custom(&f, &l.effect.settings()),
        };
        self.last_restore = Some(Instant::now());
        match res {
            Ok(s) => {
                self.state.battery = Some(s.battery);
                self.state.link = Some(s.link);
                self.publish();
                let what = match l.kind { crate::config::LightingKind::Effect => p::effect(l.effect.mode).map_or("Effect", |e| e.name), crate::config::LightingKind::Custom => "Custom colours", crate::config::LightingKind::Gradient => "Gradient" };
                self.outcome(true, format!("{why}: {what} sent over {conn}; {}. The keyboard does not confirm lighting changes, so check the keys.", describe(conn)));
            }
            Err(ak_device::Error::NoReply) => self.outcome(true, format!("{why}: sent over {conn}, but no status reply followed. Check the keys.")),
            Err(e) => { self.outcome(false, format!("{why}: not applied — {e}")); self.kb = None; self.state.device = None; self.publish(); }
        }
    }

    fn apply_keyboard(&mut self, k: &KeyboardSettings, report: bool) {
        let Some(kb) = &self.kb else {
            if report { self.outcome(false, "Keyboard settings saved, but not sent — keyboard not connected.".into()); }
            return;
        };
        let mut sent = vec![];
        let mut err = None;
        if let Some(s) = k.sleep {
            let t = match s { 1 => p::SleepTime::Min5, 2 => p::SleepTime::Min15, 3 => p::SleepTime::Min30, _ => p::SleepTime::Never };
            match kb.set_sleep_time(t) { Ok(_) | Err(ak_device::Error::NoReply) => sent.push("sleep time"), Err(e) => err = Some(e) }
        }
        if let Some(g) = k.response {
            match kb.set_response_time(g) { Ok(_) | Err(ak_device::Error::NoReply) => sent.push("key response time"), Err(e) => err = Some(e) }
        }
        if !report { return; }
        match err {
            Some(e) => self.outcome(false, format!("Keyboard settings not applied — {e}")),
            None if sent.is_empty() => self.outcome(true, "No keyboard settings selected; nothing sent.".into()),
            None => self.outcome(true, format!("Sent {} over {}. The keyboard does not confirm these settings.", sent.join(" and "), kb.info.connection)),
        }
    }
}

pub fn spawn(cfg: Config, activity: Receiver<Instant>, emit: Box<dyn Fn(Event) + Send>) -> Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("device".into()).spawn(move || Engine::run(cfg, rx, activity, emit)).expect("spawn device thread");
    tx
}

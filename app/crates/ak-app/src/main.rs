#![windows_subsystem = "windows"]
//! AK820 Control — lighting and settings for the AJAZZ AK820 MAX PLUS.

mod activity;
mod config;
mod engine;
mod import;
mod logger;
mod notify;
mod winutil;

use ak_device::Connection;
use ak_protocol::{self as p, gradient::{Direction, Gradient}, Rgb, LED_SLOTS};
use config::{Config, LightingKind, Profile};
use engine::{Cmd, Event, State};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, sync::{mpsc::Sender, Arc}};

slint::include_modules!();

struct Model_ {
    cfg: Config,
    tx: Sender<Cmd>,
    state: State,
    editing: usize,
    brush: Rgb,
    /// Custom colours being edited (not yet applied).
    draft: Vec<Rgb>,
    /// Keys selected in the Custom editor (index into p::keys()).
    sel: Vec<bool>,
    /// Last key clicked, for Shift+click ranges.
    anchor: Option<usize>,
    /// Selection when a drag-box started (Ctrl+drag adds to it).
    band_base: Vec<bool>,
}

thread_local! { static M: RefCell<Option<Model_>> = const { RefCell::new(None) }; }
fn with<R>(f: impl FnOnce(&mut Model_) -> R) -> R { M.with(|m| f(m.borrow_mut().as_mut().expect("model"))) }

const COLOUR_NAMES: [&str; 8] = ["Red", "Orange (unconfirmed)", "Yellow (unconfirmed)", "Green (unconfirmed)", "Cyan (unconfirmed)", "Blue (unconfirmed)", "Purple (unconfirmed)", "Rainbow"];
const IDLE: [u32; 7] = [0, 10, 20, 30, 60, 120, 300];
const THRESH: [u8; 8] = [5, 10, 15, 20, 25, 30, 40, 50];
const MINUTES: [u32; 7] = [5, 10, 15, 30, 60, 120, 240];
fn nearest<T: Copy + Into<u32>>(v: &[T], x: u32) -> usize {
    (0..v.len()).min_by_key(|&i| (v[i].into() as i64 - x as i64).abs()).unwrap_or(0)
}
const DIRS: [Direction; 5] = [Direction::LeftToRight, Direction::RightToLeft, Direction::TopToBottom, Direction::BottomToTop, Direction::Diagonal];

fn ss(s: impl AsRef<str>) -> SharedString { SharedString::from(s.as_ref()) }
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
fn to_color(c: Rgb) -> slint::Color { slint::Color::from_rgb_u8(c.r, c.g, c.b) }

/// Keycap colour of the physical keyboard (light alphas, grey modifiers, orange accents).
fn cap_colour(label: &str) -> Rgb {
    match label {
        "Esc" | "Enter" | "Space" => Rgb::new(0xE8, 0x73, 0x4A),
        "Tab" | "CapsLock" | "Shift" | "Ctrl" | "Win" | "Alt" | "Fn" | "Backspace" | "Del" | "Home" | "PgUp" | "PgDn" | "End"
        | "F5" | "F6" | "F7" | "F8" => Rgb::new(0x9C, 0x99, 0x95),
        _ => Rgb::new(0xF3, 0xF2, 0xEF),
    }
}

/// Keys for the keyboard picture. With `colours`, each lit key is tinted by its
/// LED colour and glows; without, the bare keycaps are shown.
fn key_cells(colours: Option<&[Rgb]>) -> ModelRc<KeyCell> { key_cells_sel(colours, &[]) }

fn custom_cells(m: &Model_) -> ModelRc<KeyCell> { key_cells_sel(Some(&m.draft), &m.sel) }

fn key_cells_sel(colours: Option<&[Rgb]>, sel: &[bool]) -> ModelRc<KeyCell> {
    let ks = p::keys();
    let minx = ks.iter().map(|k| k.x).min().unwrap_or(0) as f32;
    let miny = ks.iter().map(|k| k.y).min().unwrap_or(0) as f32;
    model(ks.iter().enumerate().map(|(i, k)| {
        let cap = cap_colour(k.label);
        let led = colours.and_then(|c| c.get(k.led as usize)).copied();
        let lit = led.is_some_and(|c| c != Rgb::BLACK);
        let face = match led {
            Some(c) if lit => Rgb::lerp(cap, c, 0.72),
            Some(_) => Rgb::new(0x55, 0x53, 0x50), // LED off: darker cap
            None => cap,
        };
        let lum = 0.299 * face.r as f32 + 0.587 * face.g as f32 + 0.114 * face.b as f32;
        let glow = led.unwrap_or(Rgb::BLACK);
        KeyCell {
            x: k.x as f32 - minx, y: k.y as f32 - miny, w: k.w as f32, h: k.h as f32,
            label: ss(k.label), face: to_color(face), glow: slint::Color::from_argb_u8(200, glow.r, glow.g, glow.b),
            lit, dark_text: lum > 140.0, selected: sel.get(i).copied().unwrap_or(false),
        }
    }).collect())
}

fn greeting() -> &'static str {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    match t.wHour { 5..=11 => "Good morning", 12..=16 => "Good afternoon", 17..=21 => "Good evening", _ => "Hello" }
}

/// Picture for Home: what the keyboard should be showing for the active profile.
fn home_keys(m: &Model_) -> ModelRc<KeyCell> {
    let prof = match current_conn(m) { Some(c) => m.cfg.profile_for(c), None => m.cfg.profile_for(Connection::Dongle) };
    match prof.lighting.frame() { Some(f) => key_cells(Some(&f.0)), None => key_cells(None) }
}

fn current_conn(m: &Model_) -> Option<Connection> { m.state.device.as_ref().map(|d| d.connection) }
fn editing_is_active(m: &Model_) -> bool { current_conn(m).is_some_and(|c| m.cfg.profile_index_for(c) == m.editing) }

fn lighting_summary(l: &config::Lighting) -> String {
    match l.kind {
        LightingKind::Effect => p::effect(l.effect.mode).map_or("Effect", |e| e.name).to_string(),
        LightingKind::Custom => "Custom colours".into(),
        LightingKind::Gradient => match &l.gradient { Gradient::Rainbow { .. } => "Rainbow gradient".into(), _ => "Gradient".into() },
    }
}

/// Push the whole model into the UI.
fn refresh(ui: &AppWindow) {
    with(|m| {
        let names: Vec<SharedString> = m.cfg.profiles.iter().map(|p| ss(&p.name)).collect();
        ui.set_profile_names(model(names.clone()));
        ui.set_editing_profile(m.editing as i32);
        ui.set_profile_usb(m.cfg.profile_usb as i32);
        ui.set_profile_dongle(m.cfg.profile_dongle as i32);
        let prof = &m.cfg.profiles[m.editing];
        ui.set_editing_name(ss(&prof.name));
        ui.set_editing_is_active(editing_is_active(m));
        ui.set_rename_text(ss(&prof.name));

        let l = &prof.lighting;
        ui.set_lighting_tab(match l.kind { LightingKind::Effect => 0, LightingKind::Custom => 1, LightingKind::Gradient => 2 });
        ui.set_active_kind(ui.get_lighting_tab());
        ui.set_effect_index(p::EFFECTS.iter().position(|e| e.mode == l.effect.mode).unwrap_or(0) as i32);
        ui.set_brightness(l.effect.brightness as f32);
        ui.set_speed(l.effect.speed as f32);
        ui.set_direction(l.effect.direction as i32);
        ui.set_colour_index(l.effect.colour_index as i32);
        m.draft = l.custom.clone();
        ui.set_custom_keys(custom_cells(m));
        ui.set_custom_dirty(false);
        match &l.gradient {
            Gradient::Rainbow { direction, .. } => { ui.set_gradient_kind(0); ui.set_gradient_dir(DIRS.iter().position(|d| d == direction).unwrap_or(0) as i32); }
            Gradient::Stops { direction, stops } => {
                ui.set_gradient_kind(if stops.len() >= 3 { 2 } else { 1 });
                ui.set_gradient_dir(DIRS.iter().position(|d| d == direction).unwrap_or(0) as i32);
                if let Some(c) = stops.first() { ui.set_stop1(ss(c.hex())); }
                if let Some(c) = stops.get(1) { ui.set_stop2(ss(c.hex())); }
                if let Some(c) = stops.get(2) { ui.set_stop3(ss(c.hex())); }
            }
        }
        ui.set_gradient_keys(key_cells(Some(&p::gradient::render(&l.gradient).0)));
        ui.set_grad_sel(0);
        ui.set_gradient_dirty(false);
        sync_gradient_picker(ui);
        ui.set_sleep_choice(prof.keyboard.sleep.map_or(0, |v| v as i32));
        ui.set_response_choice(prof.keyboard.response.map_or(0, |v| v as i32));

        let a = &m.cfg.app;
        ui.set_theme(match a.theme { config::Theme::System => 0, config::Theme::Light => 1, config::Theme::Dark => 2 });
        ui.set_autostart(a.start_with_windows);
        ui.set_start_minimized(a.start_minimized);
        ui.set_close_to_tray(a.close_to_tray);
        ui.set_idle_index(nearest(&IDLE, a.restore_after_idle_secs) as i32);
        ui.set_battery_alert(a.battery_alert);
        ui.set_threshold_index(nearest(&THRESH, a.battery_threshold as u32) as i32);
        ui.set_minutes_index(nearest(&MINUTES, a.battery_alert_minutes) as i32);
        refresh_state(ui, m);
    });
}

fn refresh_state(ui: &AppWindow, m: &Model_) {
    let st = &m.state;
    ui.set_paused_text(ss(st.paused.clone().unwrap_or_default()));
    ui.set_connected(st.device.is_some());
    ui.set_connection_text(ss(match &st.device {
        Some(d) => format!("Connected via {}", d.connection),
        None if st.paused.is_some() => "Paused".into(),
        None => "Not connected (or connected by Bluetooth, which is not supported)".into(),
    }));
    let batt = match (st.battery, st.device.as_ref().map(|d| d.connection)) {
        (Some(b), Some(Connection::Dongle)) => format!("{b} % (as reported by the receiver; it may be cached)"),
        (Some(b), _) => format!("{b} %"),
        _ => "—".into(),
    };
    ui.set_battery_text(ss(&batt));
    ui.set_battery_short(ss(match st.battery { Some(b) => format!("{b} %"), None => "—".into() }));
    ui.set_connection_short(ss(match &st.device {
        Some(d) => match d.connection { Connection::Dongle => "2.4 GHz".to_string(), Connection::Usb => "USB".to_string() },
        None if st.paused.is_some() => "Paused".into(),
        None => "Not connected".into(),
    }));
    ui.set_home_keys(home_keys(m));
    let active = current_conn(m).map(|c| m.cfg.profile_for(c));
    ui.set_active_profile_text(ss(match (current_conn(m), active) {
        (Some(c), Some(p)) => format!("{} (for {c})", p.name),
        _ => format!("2.4 GHz: {} · USB: {}", m.cfg.profiles[m.cfg.profile_index_for(Connection::Dongle)].name, m.cfg.profiles[m.cfg.profile_index_for(Connection::Usb)].name),
    }));
    let shown = active.unwrap_or_else(|| m.cfg.profile_for(Connection::Dongle));
    ui.set_lighting_summary(ss(lighting_summary(&shown.lighting)));
    ui.set_editing_is_active(editing_is_active(m));

    let mut rows = vec![];
    let mut r = |k: &str, v: String| rows.push(InfoRow { key: ss(k), value: ss(v) });
    match &st.device {
        Some(d) => {
            r("Connection", d.connection.to_string());
            r("Product", if d.product.is_empty() { "—".into() } else { d.product.clone() });
            r("Manufacturer", if d.manufacturer.is_empty() { "—".into() } else { d.manufacturer.clone() });
            r("USB IDs", format!("VID {:04X}, PID {:04X}", p::VID, d.pid));
            r("Command interface", format!("Interface {}, usage page {:04X}", d.interface, d.usage_page));
            r("Battery", batt.clone());
            r("Link byte", st.link.map_or("—".into(), |l| l.to_string()));
            r("Device path", d.path.clone());
        }
        None => r("Connection", "No AK820 command interface found".into()),
    }
    r("Firmware version", "Not readable: no read command is known for this keyboard".into());
    r("Protocol", "Output report 0, 64 bytes, header AA 55 CC 33 (device type 301)".into());
    r("App version", env!("CARGO_PKG_VERSION").into());
    ui.set_device_info(model(rows));
}

/// Save the config; on failure tell the user and return false.
fn persist(ui: &AppWindow, m: &mut Model_) -> bool {
    match config::save(&m.cfg) {
        Ok(()) => { let _ = m.tx.send(Cmd::Config(m.cfg.clone())); true }
        Err(e) => {
            ui.set_outcome_ok(false);
            ui.set_outcome_text(ss(format!("Could not save settings: {e}. Nothing was sent.")));
            ui.set_notice_text(ss(format!("Could not save settings: {e}")));
            false
        }
    }
}

/// Store lighting into the editing profile and send it if the profile is in use.
fn commit_lighting(ui: &AppWindow, f: impl FnOnce(&mut config::Lighting)) {
    with(|m| {
        let i = m.editing;
        f(&mut m.cfg.profiles[i].lighting);
        if !persist(ui, m) { return; }
        let l = m.cfg.profiles[i].lighting.clone();
        ui.set_active_kind(match l.kind { LightingKind::Effect => 0, LightingKind::Custom => 1, LightingKind::Gradient => 2 });
        if current_conn(m).is_some() && !editing_is_active(m) {
            ui.set_outcome_ok(true);
            ui.set_outcome_text(ss(format!("Saved to profile \"{}\". It is not in use on the current connection, so nothing was sent.", m.cfg.profiles[i].name)));
        } else {
            ui.set_outcome_text(ss("Sending…"));
            let _ = m.tx.send(Cmd::ApplyLighting(l));
        }
        refresh_state(ui, m);
    });
}

fn gradient_from_ui(ui: &AppWindow) -> Result<Gradient, String> {
    let direction = DIRS[ui.get_gradient_dir().clamp(0, 4) as usize];
    let kind = ui.get_gradient_kind();
    if kind == 0 { return Ok(Gradient::Rainbow { direction, hue_start: 0.0, hue_end: 0.83 }); }
    let mut stops = vec![];
    let fields = [ui.get_stop1(), ui.get_stop2(), ui.get_stop3()];
    for f in fields.iter().take(if kind == 2 { 3 } else { 2 }) {
        stops.push(Rgb::parse_hex(f).ok_or_else(|| format!("\"{f}\" is not a colour like #FF0000"))?);
    }
    Ok(Gradient::Stops { direction, stops })
}

/// Give every selected key the brush colour (the draft only; Apply sends it).
fn colour_selection(ui: &AppWindow, m: &mut Model_) {
    let ks = p::keys();
    let mut any = false;
    for (j, k) in ks.iter().enumerate() {
        if m.sel.get(j).copied().unwrap_or(false) { m.draft[k.led as usize] = m.brush; any = true; }
    }
    if any { ui.set_custom_keys(custom_cells(m)); ui.set_custom_dirty(true); }
}

fn update_selection(ui: &AppWindow, m: &mut Model_) {
    ui.set_selected_count(m.sel.iter().filter(|s| **s).count() as i32);
    ui.set_custom_keys(custom_cells(m));
}

fn set_brush(ui: &AppWindow, c: Rgb) {
    with(|m| { m.brush = c; colour_selection(ui, m); });
    ui.set_brush_r(c.r as f32); ui.set_brush_g(c.g as f32); ui.set_brush_b(c.b as f32);
    ui.set_brush_hex(ss(c.hex()));
    let (h, s, v) = c.to_hsv();
    if s > 0.0 && v > 0.0 { ui.set_brush_h(h * 360.0); }
    ui.set_brush_s(s); ui.set_brush_v(v);
}

fn stops(ui: &AppWindow) -> [SharedString; 3] { [ui.get_stop1(), ui.get_stop2(), ui.get_stop3()] }

/// Refresh the stop chips and point the gradient picker at the selected stop.
fn sync_gradient_picker(ui: &AppWindow) {
    let st = stops(ui);
    let cols: Vec<slint::Color> = st.iter().map(|t| to_color(Rgb::parse_hex(t).unwrap_or(Rgb::BLACK))).collect();
    ui.set_grad_colours(model(cols));
    let sel = ui.get_grad_sel().clamp(0, 2) as usize;
    if let Some(c) = Rgb::parse_hex(&st[sel]) {
        let (h, s, v) = c.to_hsv();
        if s > 0.0 && v > 0.0 { ui.set_grad_h(h * 360.0); }
        ui.set_grad_s(s); ui.set_grad_v(v);
    }
}

fn tray_icon_image() -> tray_icon::Icon {
    tray_icon::Icon::from_rgba(include_bytes!("../ui/tray.rgba").to_vec(), 32, 32).expect("tray icon")
}

fn main() {
    logger::init(config::dir().join("app.log"));
    let Some(_instance) = winutil::single_instance() else { return; };
    let autostarted = std::env::args().any(|a| a == "--autostart");
    log::info!("AK820 Control {} starting (autostart: {autostarted})", env!("CARGO_PKG_VERSION"));

    let first_run = !config::exists();
    let (mut cfg, recovery) = config::load();
    let mut first_run_note = None;
    if first_run {
        // First start: take over the custom colours from the original AJAZZ
        // driver (read-only) so the app does not replace the user's lighting
        // with a factory effect. Without them, the default matches the
        // keyboard's factory effect.
        if let Some(Ok((cols, n))) = import::find_db().map(|db| import::custom_colours(&db)) {
            let l = &mut cfg.profiles[0].lighting;
            l.kind = LightingKind::Custom;
            l.custom = cols;
            first_run_note = Some(format!("First start: your custom colours for {n} keys were imported from the original AJAZZ driver into the \"Default\" profile."));
        }
        cfg.sanitize();
        if let Err(e) = config::save(&cfg) { log::error!("first save failed: {e}"); }
    }
    let ui = AppWindow::new().expect("create window");
    let weak = ui.as_weak();

    // Engine events → UI thread.
    let emit_weak = weak.clone();
    let emit: Box<dyn Fn(Event) + Send> = Box::new(move |ev| {
        let w = emit_weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = w.upgrade() else { return };
            with(|m| match ev {
                Event::State(s) => { m.state = s; refresh_state(&ui, m); }
                Event::Outcome { ok, text } => { ui.set_outcome_ok(ok); ui.set_outcome_text(ss(text)); }
            });
        });
    });
    notify::register();
    let (act_tx, act_rx) = std::sync::mpsc::channel();
    activity::start(act_tx);
    let tx = engine::spawn(cfg.clone(), act_rx, emit);

    M.with(|m| *m.borrow_mut() = Some(Model_ {
        editing: cfg.profile_index_for(Connection::Dongle), cfg, tx: tx.clone(), state: State::default(),
        brush: Rgb::new(255, 255, 255), draft: vec![], sel: vec![false; p::keys().len()], anchor: None, band_base: vec![],
    }));

    // Static UI data.
    ui.set_greeting(ss(greeting()));
    ui.set_plain_keys(key_cells(None));
    ui.set_effects(model(p::EFFECTS.iter().map(|e| EffectInfo { name: ss(e.name), brightness: e.has_brightness(), speed: e.has_speed(), direction: e.has_direction(), colour: e.has_colour() }).collect()));
    ui.set_colour_names(model(COLOUR_NAMES.iter().map(ss).collect()));
    ui.set_idle_names(model(IDLE.iter().map(|&s| ss(match s { 0 => "Off".into(), s if s < 60 => format!("{s} seconds"), s => format!("{} minute{}", s / 60, if s >= 120 { "s" } else { "" }) })).collect()));
    ui.set_threshold_names(model(THRESH.iter().map(|t| ss(format!("{t} %"))).collect()));
    ui.set_minutes_names(model(MINUTES.iter().map(|&m| ss(if m < 60 { format!("{m} minutes") } else { format!("{} hour{}", m / 60, if m >= 120 { "s" } else { "" }) })).collect()));
    ui.set_config_path(ss(config::dir().display().to_string()));
    ui.set_ajazz_db_text(ss(match import::find_db() {
        Some(p) => format!("Found (used read-only for import): {}", p.display()),
        None => "Not found on this PC".into(),
    }));
    if let Some(r) = recovery { ui.set_notice_text(ss(r)); }
    if let Some(n) = first_run_note { ui.set_notice_text(ss(n)); }
    // Keep the registry in step with the stored preference.
    with(|m| if winutil::autostart_enabled() != m.cfg.app.start_with_windows { let _ = winutil::set_autostart(m.cfg.app.start_with_windows); });
    refresh(&ui);

    // ---- callbacks ----
    let w = weak.clone();
    ui.on_apply_effect(move || {
        let ui = w.unwrap();
        let e = &p::EFFECTS[ui.get_effect_index().clamp(0, p::EFFECTS.len() as i32 - 1) as usize];
        commit_lighting(&ui, |l| {
            l.kind = LightingKind::Effect;
            l.effect = config::Effect {
                mode: e.mode, brightness: ui.get_brightness().round() as u8, speed: ui.get_speed().round() as u8,
                direction: ui.get_direction() as u8, colour_index: ui.get_colour_index() as u8,
            };
        });
    });

    let w = weak.clone();
    ui.on_key_pressed(move |i, ctrl, shift| {
        let ui = w.unwrap();
        with(|m| {
            let i = i as usize;
            if i >= m.sel.len() { return; }
            match (ctrl, shift, m.anchor) {
                (_, true, Some(a)) => {
                    if !ctrl { m.sel.iter_mut().for_each(|s| *s = false); }
                    for j in a.min(i)..=a.max(i) { m.sel[j] = true; }
                }
                (true, _, _) => { m.sel[i] = !m.sel[i]; m.anchor = Some(i); }
                _ => {
                    m.sel.iter_mut().for_each(|s| *s = false);
                    m.sel[i] = true; m.anchor = Some(i);
                }
            }
            update_selection(&ui, m);
        });
    });
    let w = weak.clone();
    ui.on_band_start(move |ctrl| {
        let ui = w.unwrap();
        with(|m| {
            if !ctrl { m.sel.iter_mut().for_each(|s| *s = false); }
            m.band_base = m.sel.clone();
            update_selection(&ui, m);
        });
    });
    let w = weak.clone();
    ui.on_band_update(move |x0, y0, x1, y1| {
        let ui = w.unwrap();
        let (ax, bx, ay, by) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
        with(|m| {
            let ks = p::keys();
            let minx = ks.iter().map(|k| k.x).min().unwrap_or(0) as f32;
            let miny = ks.iter().map(|k| k.y).min().unwrap_or(0) as f32;
            for (j, k) in ks.iter().enumerate() {
                let (kx, ky) = (k.x as f32 - minx, k.y as f32 - miny);
                let hit = kx < bx && kx + k.w as f32 > ax && ky < by && ky + k.h as f32 > ay;
                m.sel[j] = m.band_base.get(j).copied().unwrap_or(false) || hit;
            }
            update_selection(&ui, m);
        });
    });
    let w = weak.clone();
    ui.on_select_all(move |on| {
        let ui = w.unwrap();
        with(|m| { m.sel.iter_mut().for_each(|s| *s = on); m.anchor = None; update_selection(&ui, m); });
    });
    let w = weak.clone();
    ui.on_fill_all(move || {
        let ui = w.unwrap();
        with(|m| { let b = m.brush; for k in p::keys() { m.draft[k.led as usize] = b; } ui.set_custom_keys(custom_cells(m)); ui.set_custom_dirty(true); });
    });
    let w = weak.clone();
    ui.on_brush_from_sliders(move || {
        let ui = w.unwrap();
        let c = Rgb::new(ui.get_brush_r().round() as u8, ui.get_brush_g().round() as u8, ui.get_brush_b().round() as u8);
        with(|m| m.brush = c);
        ui.set_brush_hex(ss(c.hex()));
    });
    let w = weak.clone();
    ui.on_brush_from_hsv(move || {
        let ui = w.unwrap();
        let c = Rgb::from_hsv(ui.get_brush_h() / 360.0, ui.get_brush_s(), ui.get_brush_v());
        ui.set_brush_r(c.r as f32); ui.set_brush_g(c.g as f32); ui.set_brush_b(c.b as f32);
        ui.set_brush_hex(ss(c.hex()));
        with(|m| { m.brush = c; colour_selection(&ui, m); });
    });
    let w = weak.clone();
    ui.on_select_stop(move |i| { let ui = w.unwrap(); ui.set_grad_sel(i); sync_gradient_picker(&ui); });
    let w = weak.clone();
    ui.on_stop_from_hsv(move || {
        let ui = w.unwrap();
        let hex = ss(Rgb::from_hsv(ui.get_grad_h() / 360.0, ui.get_grad_s(), ui.get_grad_v()).hex());
        match ui.get_grad_sel() { 0 => ui.set_stop1(hex), 1 => ui.set_stop2(hex), _ => ui.set_stop3(hex) }
        let st = stops(&ui);
        ui.set_grad_colours(model(st.iter().map(|t| to_color(Rgb::parse_hex(t).unwrap_or(Rgb::BLACK))).collect()));
        ui.invoke_gradient_changed();
    });
    let w = weak.clone();
    ui.on_brush_from_hex(move |t| {
        let ui = w.unwrap();
        match Rgb::parse_hex(&t) { Some(c) => set_brush(&ui, c), None => ui.set_brush_hex(ss(with(|m| m.brush.hex()))) }
    });
    let w = weak.clone();
    ui.on_brush_preset(move |c| {
        let ui = w.unwrap();
        set_brush(&ui, Rgb::new(c.red(), c.green(), c.blue()));
    });
    let w = weak.clone();
    ui.on_apply_custom(move || {
        let ui = w.unwrap();
        let draft = with(|m| m.draft.clone());
        commit_lighting(&ui, |l| { l.kind = LightingKind::Custom; l.custom = draft; });
        ui.set_custom_dirty(false);
    });
    let w = weak.clone();
    ui.on_import_ajazz(move || {
        let ui = w.unwrap();
        let res = import::find_db().ok_or_else(|| "The original AJAZZ driver's database was not found.".to_string())
            .and_then(|db| import::custom_colours(&db));
        match res {
            Ok((cols, n)) => with(|m| {
                m.draft = cols;
                m.draft.resize(LED_SLOTS, Rgb::BLACK);
                ui.set_custom_keys(custom_cells(m));
                ui.set_outcome_ok(true);
                ui.set_outcome_text(ss(format!("Imported colours for {n} keys from the AJAZZ driver (read-only). Click \"Apply custom colours\" to use them.")));
            }),
            Err(e) => { ui.set_outcome_ok(false); ui.set_outcome_text(ss(e)); }
        }
        ui.set_page(1);
    });
    let w = weak.clone();
    ui.on_gradient_changed(move || {
        let ui = w.unwrap();
        match gradient_from_ui(&ui) {
            Ok(g) => ui.set_gradient_keys(key_cells(Some(&p::gradient::render(&g).0))),
            Err(e) => { ui.set_outcome_ok(false); ui.set_outcome_text(ss(e)); }
        }
    });
    let w = weak.clone();
    ui.on_gradient_revert(move || { let ui = w.unwrap(); refresh(&ui); ui.set_gradient_dirty(false); });
    let w = weak.clone();
    ui.on_apply_gradient(move || {
        let ui = w.unwrap();
        match gradient_from_ui(&ui) {
            Ok(g) => {
                ui.set_gradient_keys(key_cells(Some(&p::gradient::render(&g).0)));
                commit_lighting(&ui, |l| { l.kind = LightingKind::Gradient; l.gradient = g; });
            }
            Err(e) => { ui.set_outcome_ok(false); ui.set_outcome_text(ss(e)); }
        }
    });

    // profiles
    let w = weak.clone();
    ui.on_profile_select(move |i| {
        let ui = w.unwrap();
        with(|m| m.editing = (i.max(0) as usize).min(m.cfg.profiles.len() - 1));
        refresh(&ui);
    });
    let w = weak.clone();
    ui.on_profile_new(move || {
        let ui = w.unwrap();
        with(|m| {
            let n = (1..).map(|k| format!("Profile {k}")).find(|n| !m.cfg.profiles.iter().any(|p| &p.name == n)).unwrap();
            m.cfg.profiles.push(Profile::new(&n));
            m.editing = m.cfg.profiles.len() - 1;
            persist(&ui, m);
        });
        refresh(&ui);
    });
    let w = weak.clone();
    ui.on_profile_duplicate(move || {
        let ui = w.unwrap();
        with(|m| {
            let mut p = m.cfg.profiles[m.editing].clone();
            p.name = format!("{} copy", p.name);
            m.cfg.profiles.push(p);
            m.editing = m.cfg.profiles.len() - 1;
            persist(&ui, m);
        });
        refresh(&ui);
    });
    let w = weak.clone();
    ui.on_profile_delete(move || {
        let ui = w.unwrap();
        with(|m| {
            if m.cfg.profiles.len() <= 1 { return; }
            let i = m.editing;
            m.cfg.profiles.remove(i);
            let fix = |v: &mut usize| if *v == i { *v = 0 } else if *v > i { *v -= 1 };
            fix(&mut m.cfg.profile_usb);
            fix(&mut m.cfg.profile_dongle);
            m.editing = 0;
            if persist(&ui, m) { let _ = m.tx.send(Cmd::Restore("Profile deleted")); }
        });
        refresh(&ui);
    });
    let w = weak.clone();
    ui.on_profile_rename(move || {
        let ui = w.unwrap();
        let name = ui.get_rename_text().trim().to_string();
        if name.is_empty() { return; }
        with(|m| { let i = m.editing; m.cfg.profiles[i].name = name; persist(&ui, m); });
        refresh(&ui);
    });
    let w = weak.clone();
    ui.on_mapping_changed(move || {
        let ui = w.unwrap();
        with(|m| {
            m.cfg.profile_usb = ui.get_profile_usb().max(0) as usize;
            m.cfg.profile_dongle = ui.get_profile_dongle().max(0) as usize;
            if persist(&ui, m) { let _ = m.tx.send(Cmd::Restore("Profile assignment changed")); }
            refresh_state(&ui, m);
        });
    });

    let w = weak.clone();
    ui.on_apply_keyboard(move || {
        let ui = w.unwrap();
        with(|m| {
            let i = m.editing;
            let k = config::KeyboardSettings {
                sleep: match ui.get_sleep_choice() { 0 => None, v => Some(v as u8) },
                response: match ui.get_response_choice() { 0 => None, v => Some(v as u8) },
            };
            m.cfg.profiles[i].keyboard = k.clone();
            if !persist(&ui, m) { return; }
            if current_conn(m).is_some() && !editing_is_active(m) {
                ui.set_outcome_ok(true);
                ui.set_outcome_text(ss("Saved to the profile. It is not in use on the current connection, so nothing was sent."));
            } else {
                let _ = m.tx.send(Cmd::ApplyKeyboard(k));
            }
        });
    });

    let w = weak.clone();
    ui.on_settings_changed(move || {
        let ui = w.unwrap();
        with(|m| {
            let a = &mut m.cfg.app;
            a.theme = match ui.get_theme() { 1 => config::Theme::Light, 2 => config::Theme::Dark, _ => config::Theme::System };
            a.start_minimized = ui.get_start_minimized();
            a.close_to_tray = ui.get_close_to_tray();
            a.restore_after_idle_secs = IDLE[ui.get_idle_index().clamp(0, IDLE.len() as i32 - 1) as usize];
            a.battery_alert = ui.get_battery_alert();
            a.battery_threshold = THRESH[ui.get_threshold_index().clamp(0, THRESH.len() as i32 - 1) as usize];
            a.battery_alert_minutes = MINUTES[ui.get_minutes_index().clamp(0, MINUTES.len() as i32 - 1) as usize];
            log::info!("app settings saved: idle {} s, battery alert {} below {} % every {} min", a.restore_after_idle_secs, a.battery_alert, a.battery_threshold, a.battery_alert_minutes);
            let want = ui.get_autostart();
            if want != a.start_with_windows {
                match winutil::set_autostart(want) {
                    Ok(()) => a.start_with_windows = want,
                    Err(e) => { ui.set_autostart(!want); ui.set_outcome_ok(false); ui.set_outcome_text(ss(format!("Could not change start-with-Windows: {e}"))); }
                }
            }
            persist(&ui, m);
        });
    });
    let tx2 = tx.clone();
    ui.on_restore_now(move || { let _ = tx2.send(Cmd::Restore("Re-applied on request")); });
    let w = weak.clone();
    ui.on_test_notification(move || {
        let ui = w.unwrap();
        let (ok, text) = match notify::show("AK820 Control", "Test notification: low-battery reminders will look like this.") {
            Ok(()) => (true, "Test notification sent. If nothing appeared, check that notifications are on for AK820 Control in Windows Settings > System > Notifications.".to_string()),
            Err(e) => (false, format!("Could not show a notification: {e}")),
        };
        ui.set_outcome_ok(ok); ui.set_outcome_text(ss(text));
    });
    ui.on_open_folder(move || {
        let d = config::dir();
        let _ = std::fs::create_dir_all(&d);
        let _ = std::process::Command::new("explorer").arg(d).spawn();
    });

    // ---- window close / tray ----
    // In-app caption: native drag/resize (keeps Windows snap), min/max/close.
    {
        use slint::winit_030::{winit::window::ResizeDirection, WinitWindowAccessor};
        let w = weak.clone();
        ui.on_win_drag(move || { if let Some(ui) = w.upgrade() { ui.window().with_winit_window(|ww| { let _ = ww.drag_window(); }); } });
        let w = weak.clone();
        ui.on_win_resize(move |d| {
            let dir = [ResizeDirection::East, ResizeDirection::North, ResizeDirection::NorthEast, ResizeDirection::NorthWest,
                       ResizeDirection::South, ResizeDirection::SouthEast, ResizeDirection::SouthWest, ResizeDirection::West][d.clamp(0, 7) as usize];
            if let Some(ui) = w.upgrade() { ui.window().with_winit_window(|ww| { let _ = ww.drag_resize_window(dir); }); }
        });
        let w = weak.clone();
        ui.on_win_minimize(move || { if let Some(ui) = w.upgrade() { ui.window().set_minimized(true); } });
        let w = weak.clone();
        ui.on_win_maximize(move || {
            if let Some(ui) = w.upgrade() {
                let m = !ui.window().is_maximized();
                ui.window().set_maximized(m);
                ui.set_maximized(m);
            }
        });
        let w = weak.clone();
        ui.on_win_close(move || {
            let Some(ui) = w.upgrade() else { return };
            if with(|m| m.cfg.app.close_to_tray) { let _ = ui.hide(); } else { let _ = slint::quit_event_loop(); }
        });
    }
    let w = weak.clone();
    ui.window().on_close_requested(move || {
        let to_tray = with(|m| m.cfg.app.close_to_tray);
        if !to_tray { let _ = slint::quit_event_loop(); }
        let _ = w;
        slint::CloseRequestResponse::HideWindow
    });

    let menu = tray_icon::menu::Menu::new();
    let open_item = tray_icon::menu::MenuItem::new("Open AK820 Control", true, None);
    let reapply_item = tray_icon::menu::MenuItem::new("Re-apply lighting", true, None);
    let quit_item = tray_icon::menu::MenuItem::new("Quit", true, None);
    let _ = menu.append_items(&[&open_item, &reapply_item, &tray_icon::menu::PredefinedMenuItem::separator(), &quit_item]);
    let tray = tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("AK820 Control")
        .with_icon(tray_icon_image())
        .build();
    if let Err(e) = &tray { log::error!("tray icon: {e}"); }
    let (open_id, reapply_id, quit_id) = (open_item.id().clone(), reapply_item.id().clone(), quit_item.id().clone());
    let show = {
        let w = weak.clone();
        move || { let w = w.clone(); let _ = slint::invoke_from_event_loop(move || if let Some(ui) = w.upgrade() { let _ = ui.show(); ui.window().set_minimized(false); }); }
    };
    let show2 = show.clone();
    let tx3 = tx.clone();
    tray_icon::menu::MenuEvent::set_event_handler(Some(Arc::new(move |e: tray_icon::menu::MenuEvent| {
        if e.id == open_id { show2(); }
        else if e.id == reapply_id { let _ = tx3.send(Cmd::Restore("Re-applied from the tray")); }
        else if e.id == quit_id { let _ = slint::invoke_from_event_loop(|| { let _ = slint::quit_event_loop(); }); }
    })));
    let show3 = show.clone();
    tray_icon::TrayIconEvent::set_event_handler(Some(move |e: tray_icon::TrayIconEvent| {
        if let tray_icon::TrayIconEvent::DoubleClick { .. } = e { show3(); }
    }));
    winutil::on_show_request(show);

    // --page N / --tab N open a page directly (used for documentation screenshots).
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<i32>().ok());
    if let Some(pg) = arg("--page") { ui.set_page(pg); }
    if let Some(t) = arg("--tab") { ui.set_lighting_tab(t); }
    let hidden = autostarted && with(|m| m.cfg.app.start_minimized);
    if !hidden { ui.show().expect("show window"); }
    // Rounded corners and the system shadow on Windows 11 for the frameless window.
    let round = slint::Timer::default();
    round.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(300), || unsafe {
        use windows_sys::Win32::{Graphics::Dwm::DwmSetWindowAttribute, UI::WindowsAndMessaging::FindWindowW};
        let title: Vec<u16> = "AK820 Control\0".encode_utf16().collect();
        let h = FindWindowW(std::ptr::null(), title.as_ptr());
        if !h.is_null() {
            let pref: u32 = 2; // DWMWCP_ROUND
            DwmSetWindowAttribute(h, 33, (&pref as *const u32).cast(), 4);
        }
    });
    slint::run_event_loop_until_quit().expect("event loop");
    let _ = tx.send(Cmd::Quit);
    drop(tray);
    log::info!("exit");
}

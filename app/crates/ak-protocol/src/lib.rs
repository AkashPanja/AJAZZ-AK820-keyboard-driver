//! Wire protocol of the AJAZZ AK820 MAX PLUS (device type 301), as recovered
//! from the original DeviceDriver.exe V1.0.4.6 and verified on hardware where
//! noted. Every packet is a 64-byte payload sent as HID output report ID 0:
//! `AA 55 CC 33 <cmd> <args…>`, zero padded. Lighting writes are never
//! acknowledged by the keyboard; only the status command (0x0E) replies.
//! See docs/02-protocol.md for the evidence behind each command.

mod layout_table;
pub mod color;
pub mod gradient;

pub use color::Rgb;

pub const VID: u16 = 0x1A2C;
/// Keyboard connected by cable.
pub const PID_USB: u16 = 0xA036;
/// 2.4 GHz receiver ("Shinetek 2.4 Wireless Device").
pub const PID_DONGLE: u16 = 0x8FFF;
/// Vendor usage page of the command interface (verified on the dongle, MI_00).
pub const USAGE_PAGE_VENDOR: u16 = 0xFF02;

pub const MAGIC: [u8; 4] = [0xAA, 0x55, 0xCC, 0x33];
pub const PAYLOAD_LEN: usize = 64;
/// Report as passed to `hid_write`: report ID 0 + payload.
pub const REPORT_LEN: usize = PAYLOAD_LEN + 1;

pub mod cmd {
    pub const LIGHT: u8 = 0x07;
    pub const COMMIT_CUSTOM: u8 = 0x09;
    pub const SAVE: u8 = 0x0A;
    pub const CUSTOM_ENTER: u8 = 0x0B;
    pub const SLEEP_TIME: u8 = 0x0C;
    pub const RESPONSE_TIME: u8 = 0x0D;
    pub const STATUS: u8 = 0x0E;
    pub const CUSTOM_CHUNK0: u8 = 0xF6;
}

/// Bytes of per-key colour data carried by one custom chunk (18 LEDs).
pub const CHUNK_DATA: usize = 54;
pub const CHUNKS: usize = 6;
/// LED slots addressable by the custom upload (6 × 18).
pub const LED_SLOTS: usize = CHUNKS * CHUNK_DATA / 3;

pub type Report = [u8; REPORT_LEN];

pub fn packet(cmd: u8, args: &[u8]) -> Report {
    assert!(args.len() <= PAYLOAD_LEN - 5);
    let mut r = [0u8; REPORT_LEN];
    r[1..5].copy_from_slice(&MAGIC);
    r[5] = cmd;
    r[6..6 + args.len()].copy_from_slice(args);
    r
}

/// Onboard lighting effects offered by the original driver (layout kb-k600t.xml).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub mode: u8,
    pub name: &'static str,
    /// attribute bitmask from the layout: 1 brightness, 2 speed, 4 direction, 64 colour.
    pub attr: u16,
}
impl Effect {
    pub fn has_brightness(&self) -> bool { self.attr & 1 != 0 }
    pub fn has_speed(&self) -> bool { self.attr & 2 != 0 }
    pub fn has_direction(&self) -> bool { self.attr & 4 != 0 }
    pub fn has_colour(&self) -> bool { self.attr & 64 != 0 }
}

pub const MODE_STATIC: u8 = 7;
pub const MODE_CUSTOM: u8 = 24;

/// Effects the firmware runs by itself. Host-streamed modes 22/23 (music,
/// screen) are deliberately not offered: they need the PC to stream frames.
pub const EFFECTS: &[Effect] = &[
    Effect { mode: 1, name: "Left and right ripples", attr: 71 },
    Effect { mode: 2, name: "Starry dots", attr: 3 },
    Effect { mode: 3, name: "Up and down ripples", attr: 71 },
    Effect { mode: 4, name: "Bidirectional ejection", attr: 67 },
    Effect { mode: 5, name: "Spectral cycle", attr: 3 },
    Effect { mode: 6, name: "Kaleidoscope", attr: 71 },
    Effect { mode: 7, name: "Static", attr: 65 },
    Effect { mode: 8, name: "Breathing", attr: 67 },
    Effect { mode: 9, name: "Cross", attr: 71 },
    Effect { mode: 11, name: "Single-key breathing", attr: 67 },
    Effect { mode: 12, name: "Scrolling picture", attr: 67 },
    Effect { mode: 15, name: "Top three, bottom three", attr: 67 },
    Effect { mode: 16, name: "Rain", attr: 67 },
    Effect { mode: 17, name: "Windmill", attr: 67 },
    Effect { mode: 18, name: "Sine wave", attr: 67 },
    Effect { mode: 19, name: "Galloping horse", attr: 71 },
];

pub fn effect(mode: u8) -> Option<&'static Effect> { EFFECTS.iter().find(|e| e.mode == mode) }

/// Colour choices for onboard effects (byte [10] of cmd 0x07). Only 0 (red)
/// and 7 (rainbow) are verified on hardware; the others follow the firmware's
/// palette order and are labelled as unverified in the UI.
pub const COLOUR_INDEX_RAINBOW: u8 = 7;

/// Brightness and speed are 1..=5 in the UI, sent as 0..=4.
pub const LEVEL_MAX: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightSettings {
    pub mode: u8,
    pub brightness: u8,
    pub speed: u8,
    pub direction: u8,
    pub colour_index: u8,
}

fn level(v: u8) -> u8 { v.clamp(1, LEVEL_MAX) - 1 }

/// cmd 0x07: `07 mode-1 brightness-1 speed-1 direction colour_index`.
pub fn light(s: &LightSettings) -> Report {
    packet(cmd::LIGHT, &[s.mode - 1, level(s.brightness), level(s.speed), s.direction.min(1), s.colour_index.min(7)])
}

pub fn custom_enter() -> Report { packet(cmd::CUSTOM_ENTER, &[]) }
pub fn status_query() -> Report { packet(cmd::STATUS, &[]) }

/// Sleep time option values as sent by the original driver (combo item data).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepTime { Min5 = 1, Min15 = 2, Min30 = 3, Never = 4 }
pub fn sleep_time(t: SleepTime) -> Report { packet(cmd::SLEEP_TIME, &[t as u8]) }

/// Key response time "gear" 1..=3 (1 = fastest).
pub fn response_time(gear: u8) -> Report { packet(cmd::RESPONSE_TIME, &[gear.clamp(1, 3)]) }

/// Per-LED colours for custom mode, indexed by LED slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedFrame(pub [Rgb; LED_SLOTS]);
impl Default for LedFrame { fn default() -> Self { LedFrame([Rgb::BLACK; LED_SLOTS]) } }

/// The six custom chunks F6..FB: 54 bytes of R,G,B triples each.
pub fn custom_chunks(frame: &LedFrame) -> [Report; CHUNKS] {
    let mut flat = [0u8; CHUNKS * CHUNK_DATA];
    for (i, c) in frame.0.iter().enumerate() {
        flat[i * 3..i * 3 + 3].copy_from_slice(&[c.r, c.g, c.b]);
    }
    core::array::from_fn(|n| packet(cmd::CUSTOM_CHUNK0 + n as u8, &flat[n * CHUNK_DATA..(n + 1) * CHUNK_DATA]))
}

/// Status reply `AA 55 CC 33 0E <battery %> <link>` (dongle answers from cache).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status { pub battery: u8, pub link: u8 }
pub fn parse_status(data: &[u8]) -> Option<Status> {
    let d = if data.first() == Some(&0) && data.get(1) == Some(&0xAA) { &data[1..] } else { data };
    (d.len() >= 7 && d[..4] == MAGIC && d[4] == cmd::STATUS).then(|| Status { battery: d[5], link: d[6] })
}

/// Physical key on the AK820 layout.
#[derive(Clone, Copy, Debug)]
pub struct KeyDef { pub label: &'static str, pub hid: u8, pub led: u8, pub x: u16, pub y: u16, pub w: u16, pub h: u16 }
pub fn keys() -> &'static [KeyDef] { layout_table::KEYS }

#[cfg(test)]
mod tests {
    use super::*;
    fn hex(r: &[u8]) -> String { r.iter().take(12).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ") }

    #[test] fn light_matches_trace() {
        // Trace of the original driver selecting custom: 07 17 04 03 00 07
        let r = light(&LightSettings { mode: 24, brightness: 5, speed: 4, direction: 0, colour_index: 7 });
        assert_eq!(hex(&r), "00 AA 55 CC 33 07 17 04 03 00 07 00");
        assert_eq!(r.len(), 65);
    }
    #[test] fn static_red_matches_hw_test() {
        let r = light(&LightSettings { mode: 7, brightness: 5, speed: 3, direction: 0, colour_index: 0 });
        assert_eq!(hex(&r), "00 AA 55 CC 33 07 06 04 02 00 00 00");
    }
    #[test] fn chunks_layout() {
        let mut f = LedFrame::default();
        f.0[3] = Rgb::new(0xFF, 0xA6, 0x20);
        f.0[18] = Rgb::new(1, 2, 3);
        let c = custom_chunks(&f);
        assert_eq!(&c[0][5..18], &[0xF6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xA6, 0x20]);
        assert_eq!(&c[1][5..9], &[0xF7, 1, 2, 3]);
        assert_eq!(c[5][5], 0xFB);
        assert!(c[0][60..].iter().all(|&b| b == 0));
    }
    #[test] fn status_parse() {
        assert_eq!(parse_status(&[0xAA, 0x55, 0xCC, 0x33, 0x0E, 0x4B, 0x01]), Some(Status { battery: 75, link: 1 }));
        assert_eq!(parse_status(&[0xAA, 0x55, 0xCC, 0x33, 0x07, 0x4B, 0x01]), None);
    }
    #[test] fn layout_fits_led_slots() {
        assert_eq!(keys().len(), 82);
        assert!(keys().iter().all(|k| (k.led as usize) < LED_SLOTS));
    }
    #[test] fn settings_values() {
        assert_eq!(sleep_time(SleepTime::Never)[5..7], [0x0C, 4]);
        assert_eq!(response_time(9)[5..7], [0x0D, 3]);
    }
}

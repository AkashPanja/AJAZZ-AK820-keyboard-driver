//! HID access to the AK820 command interface. Every write is checked; failed
//! writes are retried after reopening the device. Because the keyboard never
//! acknowledges lighting writes, "applied" in this crate means "all reports
//! were accepted by Windows and the device then answered a status query".

use ak_protocol as p;
use hidapi::{HidApi, HidDevice};
use std::{fmt, thread, time::{Duration, Instant}};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Connection { Usb, Dongle }
impl fmt::Display for Connection {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self { Connection::Usb => "USB cable", Connection::Dongle => "2.4 GHz receiver" })
    }
}

#[derive(Debug)]
pub enum Error { NotFound, Hid(String), NoReply }
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::NotFound => f.write_str("keyboard command interface not found"),
            Error::Hid(e) => write!(f, "HID error: {e}"),
            Error::NoReply => f.write_str("keyboard did not answer the status query"),
        }
    }
}
impl std::error::Error for Error {}
impl From<hidapi::HidError> for Error { fn from(e: hidapi::HidError) -> Self { Error::Hid(e.to_string()) } }
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub connection: Connection,
    pub pid: u16,
    pub path: String,
    pub interface: i32,
    pub usage_page: u16,
    pub product: String,
    pub manufacturer: String,
}

/// Find the command interface. USB (cable) is preferred when both the cable
/// and the receiver are present, because the keyboard then listens on USB.
pub fn find(api: &HidApi) -> Option<DeviceInfo> {
    let mut best: Option<(u8, DeviceInfo)> = None;
    for d in api.device_list().filter(|d| d.vendor_id() == p::VID) {
        let (conn, rank) = match d.product_id() {
            p::PID_USB => (Connection::Usb, 2),
            p::PID_DONGLE => (Connection::Dongle, 1),
            _ => continue,
        };
        // Dongle: verified FF02 on MI_00. USB: original driver uses MI_02 with a
        // vendor page; FF02 is preferred, any vendor page on MI_02 accepted.
        let ok = d.usage_page() == p::USAGE_PAGE_VENDOR
            || (conn == Connection::Usb && d.interface_number() == 2 && d.usage_page() >= 0xFF00);
        if !ok { continue; }
        let info = DeviceInfo {
            connection: conn, pid: d.product_id(), path: d.path().to_string_lossy().into_owned(),
            interface: d.interface_number(), usage_page: d.usage_page(),
            product: d.product_string().unwrap_or_default().to_owned(),
            manufacturer: d.manufacturer_string().unwrap_or_default().to_owned(),
        };
        let rank = rank * 2 + (d.usage_page() == p::USAGE_PAGE_VENDOR) as u8;
        if best.as_ref().map_or(true, |(r, _)| rank > *r) { best = Some((rank, info)); }
    }
    best.map(|(_, i)| i)
}

pub struct Keyboard { pub info: DeviceInfo, dev: HidDevice }

/// Pause between consecutive reports, as observed in the original driver.
const GAP: Duration = Duration::from_millis(4);

/// Reactive "single-key breathing": all LEDs off until a key is pressed.
const MODE_WAKE: u8 = 11;

impl Keyboard {
    pub fn open(api: &HidApi, info: DeviceInfo) -> Result<Self> {
        let c = std::ffi::CString::new(info.path.clone()).map_err(|e| Error::Hid(e.to_string()))?;
        let dev = api.open_path(&c)?;
        dev.set_blocking_mode(false)?;
        Ok(Keyboard { info, dev })
    }

    fn drain(&self) {
        let mut b = [0u8; 65];
        while matches!(self.dev.read(&mut b), Ok(n) if n > 0) {}
    }

    /// Write one report; retries on a failed write.
    pub fn send(&self, r: &p::Report) -> Result<()> {
        let mut last = None;
        for attempt in 0..3 {
            match self.dev.write(r) {
                Ok(n) if n >= p::REPORT_LEN - 1 => return Ok(()),
                Ok(n) => last = Some(Error::Hid(format!("short write ({n} bytes)"))),
                Err(e) => last = Some(e.into()),
            }
            log::warn!("write attempt {} failed", attempt + 1);
            thread::sleep(Duration::from_millis(30 * (attempt + 1)));
        }
        Err(last.unwrap())
    }

    pub fn send_all(&self, rs: &[p::Report], gap: Duration) -> Result<()> {
        for r in rs { self.send(r)?; thread::sleep(gap); }
        Ok(())
    }

    /// Battery/link status (cmd 0x0E). Note: the receiver answers from cache
    /// even when the keyboard is switched off.
    pub fn status(&self) -> Result<p::Status> {
        self.drain();
        self.send(&p::status_query())?;
        let end = Instant::now() + Duration::from_millis(400);
        let mut b = [0u8; 65];
        while Instant::now() < end {
            match self.dev.read_timeout(&mut b, 50) {
                Ok(n) if n > 0 => if let Some(s) = p::parse_status(&b[..n]) { return Ok(s) },
                Ok(_) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Err(Error::NoReply)
    }

    /// Apply an onboard effect (stored by the keyboard itself, verified to
    /// survive power-off for static).
    pub fn apply_effect(&self, s: &p::LightSettings) -> Result<p::Status> {
        self.send(&p::light(s))?;
        thread::sleep(Duration::from_millis(30));
        self.status()
    }

    /// Show per-key colours. Verified sequence (test E7): switch to static
    /// first so the firmware really re-enters custom mode, then 07(custom),
    /// 0B, and the six colour chunks. Not persistent across power-off.
    pub fn apply_custom(&self, frame: &p::LedFrame, base: &p::LightSettings) -> Result<p::Status> {
        // The firmware only takes the custom frame after a real mode change. Single-key
        // breathing (mode 11) starts with every LED off, so the wake step does not
        // flash (static mode flashed red for ~100 ms). Hardware test E10.
        let stat = p::LightSettings { mode: MODE_WAKE, colour_index: 0, direction: 0, ..*base };
        let cust = p::LightSettings { mode: p::MODE_CUSTOM, ..*base };
        self.send(&p::light(&stat))?;
        thread::sleep(Duration::from_millis(50));
        self.send(&p::light(&cust))?;
        thread::sleep(Duration::from_millis(15));
        self.send(&p::custom_enter())?;
        thread::sleep(Duration::from_millis(15));
        self.send_all(&p::custom_chunks(frame), GAP)?;
        thread::sleep(Duration::from_millis(20));
        self.status()
    }

    pub fn set_sleep_time(&self, t: p::SleepTime) -> Result<p::Status> { self.send(&p::sleep_time(t))?; self.status() }
    pub fn set_response_time(&self, gear: u8) -> Result<p::Status> { self.send(&p::response_time(gear))?; self.status() }
}

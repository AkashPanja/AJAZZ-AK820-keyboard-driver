//! Read-only import of custom key colours from the original AJAZZ driver's
//! database (%LOCALAPPDATA%\Device Driver Files\db\*_data_v1.db). The file is
//! opened read-only; nothing in the original installation is modified.

use ak_protocol::{keys, Rgb, LED_SLOTS};
use rusqlite::{Connection, OpenFlags};
use std::path::PathBuf;

pub fn find_db() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Device Driver Files").join("db");
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        n.starts_with("AJAZZ AK820") && n.ends_with("_data_v1.db")
    })
}

/// Returns per-LED-slot colours and the number of keys found.
pub fn custom_colours(db: &std::path::Path) -> Result<(Vec<Rgb>, usize), String> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| e.to_string())?;
    let mut st = c.prepare("SELECT key_code, key_rgb FROM t_key_light_data").map_err(|e| e.to_string())?;
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).map_err(|e| e.to_string())?;
    let mut out = vec![Rgb::BLACK; LED_SLOTS];
    let mut n = 0;
    for row in rows.flatten() {
        if let Some(k) = keys().iter().find(|k| k.hid as i64 == row.0) {
            out[k.led as usize] = Rgb::from_colorref(row.1 as u32);
            n += 1;
        }
    }
    if n == 0 { return Err("no per-key colours found in the AJAZZ database".into()); }
    Ok((out, n))
}

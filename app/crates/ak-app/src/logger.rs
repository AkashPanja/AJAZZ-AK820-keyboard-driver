//! Minimal file logger (%APPDATA%\AK820Control\app.log, trimmed at 1 MB).
use std::{fs::OpenOptions, io::Write, path::PathBuf, sync::Mutex};

struct L(Mutex<Option<std::fs::File>>);
impl log::Log for L {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Info }
    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) { return; }
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if let Some(f) = self.0.lock().unwrap().as_mut() { let _ = writeln!(f, "{t} {:5} {}", r.level(), r.args()); }
    }
    fn flush(&self) {}
}

pub fn init(path: PathBuf) {
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    if std::fs::metadata(&path).map(|m| m.len() > 1 << 20).unwrap_or(false) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    let f = OpenOptions::new().create(true).append(true).open(path).ok();
    let l: &'static L = Box::leak(Box::new(L(Mutex::new(f))));
    let _ = log::set_logger(l).map(|_| log::set_max_level(log::LevelFilter::Info));
}

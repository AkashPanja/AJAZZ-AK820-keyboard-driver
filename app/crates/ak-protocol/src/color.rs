use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rgb { pub r: u8, pub g: u8, pub b: u8 }

impl Rgb {
    pub const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
    pub const fn new(r: u8, g: u8, b: u8) -> Self { Rgb { r, g, b } }
    /// Windows COLORREF 0x00BBGGRR, as stored by the original driver.
    pub fn from_colorref(v: u32) -> Self { Rgb::new(v as u8, (v >> 8) as u8, (v >> 16) as u8) }
    pub fn hex(&self) -> String { format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b) }
    pub fn parse_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 { return None; }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
    /// h in [0,1), s,v in [0,1].
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        let h = (h.rem_euclid(1.0)) * 6.0;
        let i = h.floor() as i32;
        let f = h - i as f32;
        let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
        let (r, g, b) = match i { 0 => (v, t, p), 1 => (q, v, p), 2 => (p, v, t), 3 => (p, q, v), 4 => (t, p, v), _ => (v, p, q) };
        Rgb::new((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
    }
    /// Returns (h in [0,1), s, v).
    pub fn to_hsv(&self) -> (f32, f32, f32) {
        let (r, g, b) = (self.r as f32 / 255.0, self.g as f32 / 255.0, self.b as f32 / 255.0);
        let max = r.max(g).max(b);
        let d = max - r.min(g).min(b);
        let h = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } / 6.0;
        (h, if max == 0.0 { 0.0 } else { d / max }, max)
    }
    pub fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
        Rgb::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn conversions() {
        assert_eq!(Rgb::from_colorref(0x0020A6FF), Rgb::new(0xFF, 0xA6, 0x20));
        assert_eq!(Rgb::parse_hex("#ffa620"), Some(Rgb::new(0xFF, 0xA6, 0x20)));
        assert_eq!(Rgb::from_hsv(0.0, 1.0, 1.0), Rgb::new(255, 0, 0));
        assert_eq!(Rgb::lerp(Rgb::BLACK, Rgb::new(200, 100, 0), 0.5), Rgb::new(100, 50, 0));
    }
}

//! Gradients rendered onto the physical key positions. The keyboard cannot
//! store per-key colours across power-off, so a gradient is a custom frame the
//! app re-sends whenever the keyboard may have lost it.
use crate::{keys, LedFrame, Rgb};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Direction { #[default] LeftToRight, RightToLeft, TopToBottom, BottomToTop, Diagonal }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Gradient {
    /// Hue sweep across the board (start/end hue in 0..1).
    Rainbow { direction: Direction, hue_start: f32, hue_end: f32 },
    /// Linear blend through two or more colour stops.
    Stops { direction: Direction, stops: Vec<Rgb> },
}

impl Default for Gradient {
    fn default() -> Self { Gradient::Rainbow { direction: Direction::LeftToRight, hue_start: 0.0, hue_end: 0.83 } }
}

fn position(dir: Direction, x: f32, y: f32) -> f32 {
    match dir {
        Direction::LeftToRight => x,
        Direction::RightToLeft => 1.0 - x,
        Direction::TopToBottom => y,
        Direction::BottomToTop => 1.0 - y,
        Direction::Diagonal => (x * 0.75 + y * 0.25).clamp(0.0, 1.0),
    }
}

/// Colour at normalised position t in [0,1].
pub fn sample(g: &Gradient, t: f32) -> Rgb {
    match g {
        Gradient::Rainbow { hue_start, hue_end, .. } => Rgb::from_hsv(hue_start + (hue_end - hue_start) * t, 1.0, 1.0),
        Gradient::Stops { stops, .. } => match stops.len() {
            0 => Rgb::BLACK,
            1 => stops[0],
            n => {
                let f = t.clamp(0.0, 1.0) * (n - 1) as f32;
                let i = (f.floor() as usize).min(n - 2);
                Rgb::lerp(stops[i], stops[i + 1], f - i as f32)
            }
        },
    }
}

pub fn render(g: &Gradient) -> LedFrame {
    let dir = match g { Gradient::Rainbow { direction, .. } | Gradient::Stops { direction, .. } => *direction };
    let ks = keys();
    let cx = |k: &crate::KeyDef| k.x as f32 + k.w as f32 / 2.0;
    let cy = |k: &crate::KeyDef| k.y as f32 + k.h as f32 / 2.0;
    let (x0, x1) = ks.iter().map(cx).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (y0, y1) = ks.iter().map(cy).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let mut f = LedFrame::default();
    for k in ks {
        let t = position(dir, (cx(k) - x0) / (x1 - x0), (cy(k) - y0) / (y1 - y0));
        f.0[k.led as usize] = sample(g, t);
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn stops_endpoints() {
        let g = Gradient::Stops { direction: Direction::LeftToRight, stops: vec![Rgb::new(255, 0, 0), Rgb::new(0, 0, 255)] };
        assert_eq!(sample(&g, 0.0), Rgb::new(255, 0, 0));
        assert_eq!(sample(&g, 1.0), Rgb::new(0, 0, 255));
        let f = render(&g);
        let esc = keys().iter().find(|k| k.label == "Esc").unwrap();
        assert_eq!(f.0[esc.led as usize], Rgb::new(255, 0, 0));
    }
}

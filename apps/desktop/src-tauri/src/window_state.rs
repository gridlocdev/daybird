//! Where the window opens (PRD §14): the size and place it had when it last closed, kept on a screen that is
//! still there. All sizes are in logical pixels, as the Electron versions saved them.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedWindow {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub maximized: bool,
    /// The page's zoom (View > Zoom In), 1 for actual size.
    #[serde(default = "actual_size")]
    pub zoom: f64,
}

fn actual_size() -> f64 {
    1.0
}

impl SavedWindow {
    pub fn rect(&self) -> Rect {
        Rect { x: self.x, y: self.y, width: self.width, height: self.height }
    }
}

/// The saved window, or None when the file doesn't hold one.
pub fn parse_saved_window(raw: serde_json::Value) -> Option<SavedWindow> {
    let saved: SavedWindow = serde_json::from_value(raw).ok()?;
    (saved.width > 0.0 && saved.height > 0.0).then_some(saved)
}

fn overlap(a: Rect, b: Rect) -> f64 {
    let w = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let h = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// `value` moved into `low`–`high`; `low` wins when there is no room.
fn within(value: f64, low: f64, high: f64) -> f64 {
    value.min(high).max(low)
}

/// Where to open the window. The saved bounds go on the screen they overlap most, shrunk to fit its usable area and
/// moved fully onto it; bounds on no screen any more (a display unplugged) open centred in `fallback` at the saved
/// size, as far as it fits. Nothing saved: `fallback`.
pub fn place_window(saved: Option<Rect>, areas: &[Rect], fallback: Rect, min: (f64, f64)) -> Rect {
    let Some(saved) = saved else { return fallback };
    let best = areas.iter().copied().max_by(|a, b| overlap(saved, *a).total_cmp(&overlap(saved, *b)));
    let on_screen = best.filter(|area| overlap(saved, *area) > 0.0);
    let area = on_screen.unwrap_or(fallback);
    let width = within(saved.width, min.0.min(area.width), area.width);
    let height = within(saved.height, min.1.min(area.height), area.height);
    let (x, y) = if on_screen.is_some() {
        (
            within(saved.x, area.x, area.x + area.width - width),
            within(saved.y, area.y, area.y + area.height - height),
        )
    } else {
        (area.x + ((area.width - width) / 2.0).round(), area.y + ((area.height - height) / 2.0).round())
    };
    Rect { x, y, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MIN: (f64, f64) = (640.0, 440.0);

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn reads_what_the_electron_versions_saved() {
        let old = json!({ "x": 10, "y": -20, "width": 900, "height": 620, "maximized": true });
        let saved = parse_saved_window(old).unwrap();
        assert_eq!((saved.rect(), saved.maximized, saved.zoom), (rect(10.0, -20.0, 900.0, 620.0), true, 1.0));
        assert!(parse_saved_window(json!({ "x": 1, "y": 1, "width": 0, "height": 5 })).is_none());
        assert!(parse_saved_window(json!({ "x": "1" })).is_none());
        assert!(parse_saved_window(json!(null)).is_none());
    }

    #[test]
    fn opens_on_a_screen_that_is_there() {
        let screen = rect(0.0, 25.0, 1440.0, 875.0);
        let second = rect(1440.0, 0.0, 1920.0, 1080.0);
        let fallback = rect(0.0, 25.0, 1100.0, 760.0);
        let place = |saved, areas: &[Rect]| place_window(saved, areas, fallback, MIN);
        assert_eq!(place(None, &[screen]), fallback);
        let kept = rect(1500.0, 50.0, 1000.0, 700.0);
        assert_eq!(place(Some(kept), &[screen, second]), kept);
        // Its screen is gone: centred in the fallback, at its own size.
        assert_eq!(place(Some(kept), &[screen]), rect(50.0, 55.0, 1000.0, 700.0));
        // Partly off the edge, and too tall.
        let odd = rect(1300.0, 100.0, 700.0, 2000.0);
        assert_eq!(place(Some(odd), &[screen]), rect(740.0, 25.0, 700.0, 875.0));
        // Saved smaller than the window may be.
        assert_eq!(place(Some(rect(5.0, 30.0, 100.0, 100.0)), &[screen]), rect(5.0, 30.0, 640.0, 440.0));
        // A screen smaller than the smallest window: all of it.
        let tiny = rect(0.0, 0.0, 600.0, 400.0);
        assert_eq!(place(Some(rect(5.0, 5.0, 700.0, 500.0)), &[tiny]), tiny);
    }
}

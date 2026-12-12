//! The tray shows either the percentage left on a chosen quota or a vessel
//! showing how many tracked apps are ready. A dot beside the vessel means
//! some app's state is unknown.
//!
//! Drawn on a 16-unit grid and scaled to the taskbar's real icon size, with
//! edges snapped to whole pixels so it stays crisp at 100% as well as 200%.

use roomleft_core::view::{Severity, Tray, TrayState};

type Rgb = (u8, u8, u8);

struct Palette {
    ink: Rgb,
    low: Rgb,
    critical: Rgb,
}

const ON_DARK: Palette =
    Palette { ink: (255, 255, 255), low: (233, 180, 88), critical: (241, 118, 118) };
const ON_LIGHT: Palette = Palette { ink: (27, 29, 33), low: (168, 97, 8), critical: (188, 55, 55) };

impl Palette {
    fn tone(&self, severity: Option<Severity>) -> Rgb {
        match severity {
            Some(Severity::Critical) => self.critical,
            Some(Severity::Low) => self.low,
            _ => self.ink,
        }
    }
}

/// Single-stroke numerals on a 4 × 8 grid. At 16px a system font's built-in
/// spacing would leave very little room for the digits, especially "100".
fn glyph(c: u8) -> &'static [(u8, u8)] {
    match c {
        b'0' => &[(0, 2), (1, 0), (3, 0), (4, 2), (4, 6), (3, 8), (1, 8), (0, 6), (0, 2)],
        b'1' => &[(0, 2), (2, 0), (2, 8), (0, 8), (4, 8)],
        b'2' => &[(0, 1), (1, 0), (3, 0), (4, 1), (4, 3), (0, 8), (4, 8)],
        b'3' => &[(0, 0), (4, 0), (1, 4), (3, 4), (4, 5), (4, 7), (3, 8), (1, 8), (0, 7)],
        b'4' => &[(0, 0), (0, 5), (4, 5), (3, 5), (3, 2), (3, 8)],
        b'5' => &[(4, 0), (0, 0), (0, 4), (3, 4), (4, 5), (4, 7), (3, 8), (1, 8), (0, 7)],
        b'6' => &[
            (4, 1), (3, 0), (1, 0), (0, 2), (0, 7), (1, 8), (3, 8), (4, 7), (4, 5), (3, 4), (0, 4),
        ],
        b'7' => &[(0, 0), (4, 0), (1, 8)],
        b'8' => &[
            (1, 4), (0, 3), (0, 1), (1, 0), (3, 0), (4, 1), (4, 3), (3, 4),
            (1, 4), (0, 5), (0, 7), (1, 8), (3, 8), (4, 7), (4, 5), (3, 4),
        ],
        b'9' => &[
            (0, 7), (1, 8), (3, 8), (4, 6), (4, 1), (3, 0), (1, 0), (0, 1), (0, 3), (1, 4), (4, 4),
        ],
        b'<' => &[(4, 1), (0, 4), (4, 7)],
        _ => &[],
    }
}

/// Percentage left in RGBA. Use the same rounding and thresholds as the flyout.
pub fn number(left: f64, size: u32, light: bool) -> Vec<u8> {
    let palette = if light { &ON_LIGHT } else { &ON_DARK };
    let (r, g, b) = palette.tone(Some(Severity::of(left)));
    let text = roomleft_core::format::percent(left.clamp(0.0, 100.0));
    let scale = size as f32 / 16.0;
    let (width, height, stroke) = match text.len() {
        1 => (8.0, 12.0, 2.0),
        2 => (6.0, 10.0, 1.8),
        _ => (4.0, 10.0, 1.25),
    };
    let width = (width * scale).round();
    let height = (height * scale).round();
    let radius = stroke * scale / 2.0;
    let advance = width + if text.len() == 2 { 2.0 * scale.floor() } else { scale.round() };
    let start = ((size as f32 - width - (text.len() - 1) as f32 * advance) / 2.0).floor();
    let top = ((size as f32 - height) / 2.0).floor();
    let span = |a: f32, b: f32| {
        (a.min(b) - radius) as u32..((a.max(b) + radius).ceil() as u32).min(size)
    };
    let mut pixels = vec![0; (size * size * 4) as usize];
    for (i, c) in text.bytes().enumerate() {
        let origin = start + advance * i as f32;
        let point = |(x, y): (u8, u8)| {
            (
                origin + radius + x as f32 * (width - 2.0 * radius) / 4.0,
                top + radius + y as f32 * (height - 2.0 * radius) / 8.0,
            )
        };
        for segment in glyph(c).windows(2) {
            let (x, y) = point(segment[0]);
            let (end_x, end_y) = point(segment[1]);
            let (dx, dy) = (end_x - x, end_y - y);
            // Blend the outside pixel of each stroke by distance to the segment.
            // Overlapping strokes share coverage so corners keep an even weight.
            for py in span(y, end_y) {
                for px in span(x, end_x) {
                    let (u, v) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                    let t = ((u * dx + v * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    let distance = ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt();
                    let alpha = ((radius + 0.5 - distance) * 255.0).round() as u8;
                    let k = ((py * size + px) * 4) as usize;
                    if alpha > pixels[k + 3] {
                        pixels[k..k + 4].copy_from_slice(&[r, g, b, alpha]);
                    }
                }
            }
        }
    }
    pixels
}

#[derive(Clone, Copy)]
struct Rect {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Rect {
    /// A rectangle given in grid units, scaled and snapped to whole pixels.
    fn units(x0: f32, y0: f32, x1: f32, y1: f32, scale: f32) -> Self {
        Rect {
            x0: (x0 * scale).round(),
            y0: (y0 * scale).round(),
            x1: (x1 * scale).round(),
            y1: (y1 * scale).round(),
        }
    }

    fn inset(self, by: f32) -> Self {
        Rect { x0: self.x0 + by, y0: self.y0 + by, x1: self.x1 - by, y1: self.y1 - by }
    }

    /// Is the point inside this rectangle with corners rounded to `radius`?
    fn contains(self, x: f32, y: f32, radius: f32) -> bool {
        if x < self.x0 || x >= self.x1 || y < self.y0 || y >= self.y1 {
            return false;
        }
        let r = radius.min((self.x1 - self.x0) / 2.0).min((self.y1 - self.y0) / 2.0).max(0.0);
        let dx = (self.x0 + r - x).max(x - (self.x1 - r)).max(0.0);
        let dy = (self.y0 + r - y).max(y - (self.y1 - r)).max(0.0);
        dx * dx + dy * dy <= r * r
    }
}

struct Layer {
    rect: Rect,
    radius: f32,
    /// A hole cut out of the rectangle, which turns it into an outline.
    hole: Option<(Rect, f32)>,
    colour: Rgb,
    alpha: f32,
}

/// RGBA pixels for a `size` × `size` icon.
pub fn render(tray: &Tray, size: u32, light_taskbar: bool) -> Vec<u8> {
    let palette = if light_taskbar { &ON_LIGHT } else { &ON_DARK };
    let scale = size as f32 / 16.0;
    let stroke = scale.round().max(1.0);
    let ink_alpha = 0.92;

    let tone = palette.tone(tray.severity);
    let (outline, outline_alpha) = match tray.state {
        TrayState::Empty => (palette.critical, 1.0),
        TrayState::Level if tray.severity == Some(Severity::Critical) => (palette.critical, 1.0),
        _ => (palette.ink, ink_alpha),
    };

    let body = Rect::units(3.0, 1.0, 13.0, 15.0, scale);
    let corner = 2.0 * scale;
    let mut layers = vec![Layer {
        rect: body,
        radius: corner,
        hole: Some((body.inset(stroke), (corner - stroke).max(0.0))),
        colour: outline,
        alpha: outline_alpha,
    }];

    // The liquid sits one stroke clear of the outline: ten rows of one unit each.
    let well = Rect::units(5.0, 3.0, 11.0, 13.0, scale);
    let solid = |rect: Rect, colour: Rgb, alpha: f32| Layer {
        rect,
        radius: 0.5 * scale,
        hole: None,
        colour,
        alpha,
    };
    match tray.state {
        TrayState::Level => {
            let rows = (tray.left.unwrap_or(0.0) / 10.0).ceil().clamp(1.0, 10.0) as f32;
            let top = (13.0 - rows) * scale;
            let fill_alpha = if tray.severity == Some(Severity::Healthy) { ink_alpha } else { 1.0 };
            layers.push(solid(Rect { y0: top.round(), ..well }, tone, fill_alpha));
        }
        // Nothing ready is an empty red vessel.
        TrayState::Empty => {}
        TrayState::Attention => {
            layers.push(solid(Rect::units(7.0, 4.0, 9.0, 9.0, scale), palette.ink, ink_alpha));
            layers.push(solid(Rect::units(7.0, 10.0, 9.0, 12.0, scale), palette.ink, ink_alpha));
        }
        TrayState::Loading => {
            // Three dots, laid out in whole pixels so they are the same size and
            // evenly spaced at every scale.
            // Rounded down, so the row always clears the walls with room to spare.
            let dot = scale.floor().max(1.0);
            let start = ((size as f32 - 5.0 * dot) / 2.0).round();
            let top = ((size as f32 - dot) / 2.0).round();
            for i in 0..3 {
                let x = start + i as f32 * 2.0 * dot;
                layers.push(Layer {
                    rect: Rect { x0: x, y0: top, x1: x + dot, y1: top + dot },
                    radius: 0.0,
                    hole: None,
                    colour: palette.ink,
                    alpha: ink_alpha * 0.8,
                });
            }
        }
    }

    if tray.unsure {
        // Something could not be checked: a dot in the corner the vessel leaves free.
        layers.push(solid(Rect::units(13.0, 1.0, 15.0, 3.0, scale), palette.ink, ink_alpha));
    }

    // Four by four samples per pixel: straight edges land on pixel boundaries,
    // so only the rounded corners end up anti-aliased.
    const SAMPLES: u32 = 4;
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    for py in 0..size {
        for px in 0..size {
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = px as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    // The last layer covering the sample wins.
                    let hit = layers.iter().rev().find(|layer| {
                        layer.rect.contains(x, y, layer.radius)
                            && !layer.hole.is_some_and(|(hole, radius)| hole.contains(x, y, radius))
                    });
                    if let Some(layer) = hit {
                        r += layer.colour.0 as f32 * layer.alpha;
                        g += layer.colour.1 as f32 * layer.alpha;
                        b += layer.colour.2 as f32 * layer.alpha;
                        a += layer.alpha;
                    }
                }
            }
            if a > 0.0 {
                let i = ((py * size + px) * 4) as usize;
                let samples = (SAMPLES * SAMPLES) as f32;
                pixels[i] = (r / a).round() as u8;
                pixels[i + 1] = (g / a).round() as u8;
                pixels[i + 2] = (b / a).round() as u8;
                pixels[i + 3] = (a / samples * 255.0).round() as u8;
            }
        }
    }
    pixels
}

/// Whether the taskbar is light. Windows keeps this apart from the app theme.
pub fn taskbar_is_light() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
        };
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("SystemUsesLightTheme");
        let mut value: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut value as *mut u32 as *mut core::ffi::c_void,
                &mut size,
            )
        };
        status == 0 && value == 1
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(pixels: &[u8], size: u32, x: u32, y: u32) -> u8 {
        pixels[((y * size + x) * 4 + 3) as usize]
    }

    fn colour(pixels: &[u8], size: u32, x: u32, y: u32) -> Rgb {
        let i = ((y * size + x) * 4) as usize;
        (pixels[i], pixels[i + 1], pixels[i + 2])
    }

    fn level(left: f64, severity: Severity) -> Tray {
        Tray { state: TrayState::Level, left: Some(left), severity: Some(severity), unsure: false }
    }

    #[test]
    fn quota_numbers_keep_every_value_distinct_including_a_sliver_and_full() {
        for size in [16, 20, 24, 32] {
            let mut shapes = std::collections::HashSet::new();
            for left in (0..=100).map(f64::from).chain([0.4]) {
                let pixels = number(left, size, false);
                assert_eq!(pixels.len(), (size * size * 4) as usize);
                let mask: Vec<_> = pixels.chunks_exact(4).map(|p| p[3] > 127).collect();
                assert!(mask.contains(&true));
                assert!(shapes.insert(mask), "duplicate glyph for {left} at {size}px");
                for row in 0..size {
                    assert_eq!(alpha(&pixels, size, 0, row), 0);
                    assert_eq!(alpha(&pixels, size, size - 1, row), 0);
                }
            }
        }
    }

    #[test]
    fn quota_numbers_round_down_but_colour_uses_the_exact_reading() {
        for (light, palette) in [(true, &ON_LIGHT), (false, &ON_DARK)] {
            assert_eq!(number(99.9, 16, light), number(99.0, 16, light));
            assert_eq!(number(0.01, 16, light), number(0.99, 16, light));
            for (left, ink) in [
                (0.0, palette.critical),
                (10.0, palette.critical),
                (10.1, palette.low),
                (30.0, palette.low),
                (30.1, palette.ink),
                (100.0, palette.ink),
            ] {
                for p in number(left, 16, light).chunks_exact(4).filter(|p| p[3] > 0) {
                    assert_eq!((p[0], p[1], p[2]), ink);
                }
            }
        }
    }

    #[test]
    fn fills_from_the_bottom_one_row_per_ten_percent() {
        let px = render(&level(38.0, Severity::Healthy), 16, false);
        // 38% left is four rows: y 9..13 filled, y 8 empty, inside the well (x 5..11).
        for y in 9..13 {
            assert!(alpha(&px, 16, 7, y) > 200, "row {y} should be filled");
        }
        assert_eq!(alpha(&px, 16, 7, 8), 0);
        assert_eq!(alpha(&px, 16, 7, 3), 0);
        // The outline is there, and the gap between outline and liquid is clear.
        assert!(alpha(&px, 16, 3, 8) > 200);
        assert_eq!(alpha(&px, 16, 4, 10), 0);
        // Outside the vessel nothing is drawn.
        assert_eq!(alpha(&px, 16, 0, 8), 0);
        assert_eq!(alpha(&px, 16, 15, 8), 0);
    }

    #[test]
    fn a_sliver_still_shows_one_row_and_full_fills_all_ten() {
        let sliver = render(&level(0.4, Severity::Critical), 16, false);
        assert!(alpha(&sliver, 16, 7, 12) > 200);
        assert_eq!(alpha(&sliver, 16, 7, 11), 0);
        let full = render(&level(100.0, Severity::Healthy), 16, false);
        assert!(alpha(&full, 16, 7, 3) > 200);
    }

    #[test]
    fn colour_only_when_low_or_critical() {
        let healthy = render(&level(80.0, Severity::Healthy), 16, false);
        assert_eq!(colour(&healthy, 16, 7, 10), ON_DARK.ink);
        let low = render(&level(23.0, Severity::Low), 16, false);
        assert_eq!(colour(&low, 16, 7, 12), ON_DARK.low);
        assert_eq!(colour(&low, 16, 3, 8), ON_DARK.ink);
        let critical = render(&level(8.0, Severity::Critical), 16, false);
        assert_eq!(colour(&critical, 16, 7, 12), ON_DARK.critical);
        assert_eq!(colour(&critical, 16, 3, 8), ON_DARK.critical);
    }

    #[test]
    fn nothing_left_is_an_empty_red_vessel() {
        let tray = Tray {
            state: TrayState::Empty,
            left: Some(0.0),
            severity: Some(Severity::Critical),
            unsure: false,
        };
        let px = render(&tray, 16, false);
        assert_eq!(colour(&px, 16, 3, 8), ON_DARK.critical);
        for y in 3..13 {
            assert_eq!(alpha(&px, 16, 7, y), 0, "row {y} should be empty");
        }
    }

    #[test]
    fn loading_dots_are_even_at_every_size() {
        for size in [16u32, 20, 24, 32] {
            let tray =
                Tray { state: TrayState::Loading, left: None, severity: None, unsure: false };
            let px = render(&tray, size, false);
            let row = size / 2;
            // Runs of lit pixels across the middle row: wall, three dots, wall.
            let mut runs: Vec<u32> = Vec::new();
            let mut run = 0;
            for x in 0..size {
                if alpha(&px, size, x, row) > 0 {
                    run += 1;
                } else if run > 0 {
                    runs.push(run);
                    run = 0;
                }
            }
            assert_eq!(runs.len(), 5, "two walls and three dots at {size}px, got {runs:?}");
            let dots = &runs[1..4];
            assert!(dots.iter().all(|r| *r == dots[0]), "equal dots at {size}px, got {runs:?}");
        }
    }

    #[test]
    fn dark_ink_on_a_light_taskbar() {
        let px = render(&level(80.0, Severity::Healthy), 16, true);
        assert_eq!(colour(&px, 16, 7, 10), ON_LIGHT.ink);
    }

    #[test]
    fn half_the_apps_ready_is_a_half_full_vessel() {
        // Two of four ready: five of the ten rows, in neutral ink.
        let px = render(&level(50.0, Severity::Healthy), 16, false);
        assert!(alpha(&px, 16, 7, 8) > 200);
        assert_eq!(alpha(&px, 16, 7, 7), 0);
        assert_eq!(colour(&px, 16, 7, 10), ON_DARK.ink);
    }

    #[test]
    fn a_dot_marks_an_app_whose_state_is_unknown() {
        let sure = render(&level(50.0, Severity::Healthy), 16, false);
        assert_eq!(alpha(&sure, 16, 13, 1), 0);
        let unsure = render(&Tray { unsure: true, ..level(50.0, Severity::Healthy) }, 16, false);
        assert!(alpha(&unsure, 16, 13, 1) > 200);
        assert!(alpha(&unsure, 16, 14, 2) > 200);
    }

    /// Writes every state at every size as raw RGBA, for looking at the icon:
    /// `ROOMLEFT_TRAY_DUMP=<folder> cargo test -p roomleft dump_icons -- --ignored`.
    /// Files are named `<state>-<taskbar>-<size>.rgba`.
    #[test]
    #[ignore]
    fn dump_icons() {
        let Ok(dir) = std::env::var("ROOMLEFT_TRAY_DUMP") else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let plain = |state| Tray { state, left: None, severity: None, unsure: false };
        let states = [
            ("1-healthy", level(72.0, Severity::Healthy)),
            ("2-low", level(23.0, Severity::Low)),
            ("3-critical", level(8.0, Severity::Critical)),
            ("4-empty", Tray { state: TrayState::Empty, left: Some(0.0), severity: Some(Severity::Critical), unsure: false }),
            ("5-unsure", Tray { unsure: true, ..level(50.0, Severity::Healthy) }),
            ("6-attention", plain(TrayState::Attention)),
            ("7-loading", plain(TrayState::Loading)),
        ];
        for (name, tray) in states {
            for (taskbar, light) in [("dark", false), ("light", true)] {
                for size in [16u32, 24, 32] {
                    let path = format!("{dir}/{name}-{taskbar}-{size}.rgba");
                    std::fs::write(path, render(&tray, size, light)).unwrap();
                }
            }
        }
    }

    #[test]
    fn scales_to_other_taskbar_sizes() {
        for size in [20, 24, 32] {
            let px = render(&level(50.0, Severity::Healthy), size, false);
            assert_eq!(px.len(), (size * size * 4) as usize);
            let s = size as f32 / 16.0;
            // Middle of the bottom row of the well is filled, top row is not.
            assert!(alpha(&px, size, (8.0 * s) as u32, (12.2 * s) as u32) > 200);
            assert_eq!(alpha(&px, size, (8.0 * s) as u32, (4.0 * s) as u32), 0);
        }
    }
}

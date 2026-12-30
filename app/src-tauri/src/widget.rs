//! The strip, small button and expanded pages share one native window. Keep
//! the corner closest to the monitor edge fixed when changing its size.
use serde::{Deserialize, Serialize};
use tauri::{PhysicalPosition, PhysicalSize};

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Tray,
    Expanded,
    Mini,
    Overview,
    Board,
    Compact,
    Widget,
}

impl Mode {
    pub fn compact(self) -> bool {
        matches!(self, Self::Mini | Self::Overview | Self::Board | Self::Compact | Self::Widget)
    }

    pub fn size(self, height: f64, room: f64, api: bool) -> (f64, f64) {
        match self {
            Self::Widget => (if api { 260.0 } else { 172.0 }, 40.0),
            // The Devices card grows with up to three selected peers per page.
            Self::Mini => (416.0, height.clamp(48.0, room.clamp(48.0, 244.0))),
            // The combined widget grows and shrinks with its two tables and alerts.
            Self::Overview => (416.0, height.clamp(48.0, room.clamp(48.0, 580.0))),
            // Always open, so it stays small: every number, no headings to scroll past.
            Self::Board => (384.0, height.clamp(48.0, room.clamp(48.0, 420.0))),
            Self::Compact => (300.0, height.clamp(48.0, room.clamp(48.0, 340.0))),
            _ => (416.0, height.clamp(48.0, room.clamp(48.0, 680.0))),
        }
    }
}

// Coordinates refer to a pixel inside the client area, including on displays
// to the left or above the primary one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Corner {
    pub x: i32,
    pub y: i32,
    right: bool,
    bottom: bool,
}

impl Corner {
    /// Save Mac coordinates in points. Scale the outer edge (one past
    /// the last pixel on far edges) so the widget doesn't drift on resize.
    #[cfg(target_os = "macos")]
    pub fn scaled(self, factor: f64) -> Self {
        let axis = |value: i32, far: bool| {
            let edge = i32::from(far);
            (((f64::from(value) + f64::from(edge)) * factor).round() as i32).saturating_sub(edge)
        };
        Self { x: axis(self.x, self.right), y: axis(self.y, self.bottom), ..self }
    }

    pub fn capture(
        origin: PhysicalPosition<i32>,
        size: PhysicalSize<u32>,
        area: &tauri::PhysicalRect<i32, u32>,
    ) -> Self {
        let right = origin.x + size.width as i32 / 2 > area.position.x + area.size.width as i32 / 2;
        let bottom =
            origin.y + size.height as i32 / 2 > area.position.y + area.size.height as i32 / 2;
        Self {
            x: origin.x + if right { size.width.saturating_sub(1) as i32 } else { 0 },
            y: origin.y + if bottom { size.height.saturating_sub(1) as i32 } else { 0 },
            right,
            bottom,
        }
    }

    pub fn place(
        self,
        size: PhysicalSize<u32>,
        area: &tauri::PhysicalRect<i32, u32>,
    ) -> (i32, i32) {
        let axis = |value: i32, far: bool, length: u32, start: i32, space: u32| {
            let offset = if far { length.saturating_sub(1) as i32 } else { 0 };
            value.saturating_sub(offset).clamp(start, start + space.saturating_sub(length) as i32)
        };
        (
            axis(self.x, self.right, size.width, area.position.x, area.size.width),
            axis(self.y, self.bottom, size.height, area.position.y, area.size.height),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn saved_widget_coordinates_survive_a_retina_scale_change() {
        let pixels = Corner { x: -301, y: 1203, right: true, bottom: true };
        let points = pixels.scaled(0.5);
        assert_eq!((points.x, points.y), (-151, 601));
        assert_eq!(points.scaled(2.0), pixels);
    }

    #[test]
    fn overview_stays_floating_and_respects_the_work_area() {
        assert!(Mode::Overview.compact());
        assert_eq!(Mode::Overview.size(441.0, 700.0, false), (416.0, 441.0));
        assert_eq!(Mode::Overview.size(593.0, 720.0, false), (416.0, 580.0));
        assert_eq!(Mode::Overview.size(530.0, 490.0, false), (416.0, 490.0));
    }

    #[test]
    fn the_board_is_narrow_and_stays_floating() {
        assert!(Mode::Board.compact());
        assert_eq!(Mode::Board.size(177.0, 700.0, false), (384.0, 177.0));
        assert_eq!(Mode::Board.size(500.0, 700.0, false), (384.0, 420.0));
        assert!(Mode::Compact.compact());
        assert_eq!(Mode::Compact.size(116.0, 700.0, false), (300.0, 116.0));
    }

    #[test]
    fn expanding_near_the_taskbar_keeps_the_same_corner() {
        let area = tauri::PhysicalRect {
            position: PhysicalPosition::new(-1920, -200),
            size: PhysicalSize::new(1920, 1040),
        };
        let small = PhysicalSize::new(216, 60);
        let corner = Corner::capture(PhysicalPosition::new(-230, 768), small, &area);
        assert_eq!(corner.place(PhysicalSize::new(624, 1020), &area), (-638, -192));
        assert_eq!(corner.place(small, &area), (-230, 768));
    }

    #[test]
    fn clamping_a_large_page_does_not_move_the_button() {
        let area = tauri::PhysicalRect {
            position: PhysicalPosition::new(0, 0),
            size: PhysicalSize::new(800, 600),
        };
        let small = PhysicalSize::new(172, 40);
        let corner = Corner::capture(PhysicalPosition::new(300, 250), small, &area);
        assert_eq!(corner.place(PhysicalSize::new(416, 560), &area), (300, 40));
        assert_eq!(corner.place(small, &area), (300, 250));
        assert_eq!(Mode::Expanded.size(750.0, 568.0, false), (416.0, 568.0));
        assert_eq!(Mode::Widget.size(750.0, 568.0, false), (172.0, 40.0));
    }

    #[test]
    fn api_balance_expands_only_the_button_and_keeps_its_anchor() {
        assert_eq!(Mode::Widget.size(40.0, 680.0, true), (260.0, 40.0));
        assert_eq!(Mode::Mini.size(40.0, 680.0, true), (416.0, 48.0));
        assert_eq!(Mode::Mini.size(148.0, 680.0, false), (416.0, 148.0));
        assert_eq!(Mode::Mini.size(680.0, 680.0, false), (416.0, 244.0));
        assert_eq!(Mode::Mini.size(232.0, 215.0, false), (416.0, 215.0));
        assert_eq!(Mode::Expanded.size(490.0, 680.0, true), (416.0, 490.0));
        let area = tauri::PhysicalRect {
            position: PhysicalPosition::new(0, 0),
            size: PhysicalSize::new(1920, 1080),
        };
        let anchor =
            Corner::capture(PhysicalPosition::new(1728, 1020), PhysicalSize::new(172, 40), &area);
        assert_eq!(anchor.place(PhysicalSize::new(260, 40), &area), (1640, 1020));
        assert_eq!(anchor.place(PhysicalSize::new(172, 40), &area), (1728, 1020));
    }
}

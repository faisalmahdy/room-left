//! AppKit uses points for window coordinates. Tauri's status-item rectangle
//! and each monitor's visible work area use that display's backing pixels.
use roomleft_core::view::{Tray, TrayState};
use tauri::{AppHandle, LogicalPosition, PhysicalPosition, PhysicalRect, PhysicalSize};

use crate::TRAY;

/// Keep the observer for the lifetime of the menu bar app. The callback
/// signals the scheduler and never runs a provider on the AppKit thread.
pub fn on_wake(callback: impl Fn() + Send + Sync + 'static) {
    use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification};
    use objc2_foundation::NSNotification;
    use std::ptr::NonNull;

    let block = block2::RcBlock::new(move |_: NonNull<NSNotification>| callback());
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: no object filter or queue. The center retains the sendable
    // block, whose captures are owned for the entire process lifetime.
    unsafe {
        let _ = center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidWakeNotification),
            None,
            None,
            &block,
        );
    }
}

/// Return desktop points, just like Core Graphics monitor_from_point. Two
/// displays with different scales can overlap in *pixel* coordinates. Use
/// the status item's own backing scale even before the flyout has moved.
pub fn menu_center(app: &AppHandle) -> Option<LogicalPosition<f64>> {
    app.tray_by_id(TRAY)?
        .with_inner_tray_icon(|icon| {
            let button = icon
                .ns_status_item()?
                .button(objc2::MainThreadMarker::new()?)?;
            let scale = button.window()?.backingScaleFactor();
            let rect = icon.rect()?;
            let (p, s) = (rect.position, rect.size);
            if s.width == 0 || s.height == 0 {
                return None;
            }
            Some(
                PhysicalPosition::new(
                    p.x + f64::from(s.width) / 2.0,
                    p.y + f64::from(s.height) / 2.0,
                )
                .to_logical(scale),
            )
        })
        .ok()?
}

/// Center on the menu item. A brand-new item may not have a frame yet.
/// Keep the first launch on the same edge even in that case.
pub fn origin(
    area: &PhysicalRect<i32, u32>,
    scale: f64,
    anchor: Option<PhysicalPosition<f64>>,
    size: PhysicalSize<u32>,
) -> (i32, i32) {
    let margin = (8.0 * scale).round() as i32;
    let left = area.position.x;
    let right = left + area.size.width.saturating_sub(size.width) as i32;
    let inset = margin.min((right - left) / 2);
    let x = anchor.map_or(right, |pos| pos.x.round() as i32 - size.width as i32 / 2);
    (
        x.clamp(left + inset, right - inset),
        area.position.y + margin,
    )
}

/// AppKit typesets the percentage next to the template glyph. Both indicate
/// the pinned quota, and both stop showing it as soon as it becomes stale.
pub fn menu_reading(mut icon: Tray, pinned: bool, number: Option<f64>) -> (Tray, Option<String>) {
    if !pinned {
        return (icon, None);
    }
    let Some(left) = number else {
        return (icon, Some("—".into()));
    };
    icon.state = if left > 0.0 {
        TrayState::Level
    } else {
        TrayState::Empty
    };
    icon.left = Some(left);
    icon.unsure = false;
    (
        icon,
        Some(format!("{}%", roomleft_core::format::percent(left))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_visible_top_edge_on_retina_and_negative_displays() {
        let area = PhysicalRect {
            position: PhysicalPosition::new(-2880, -1020),
            size: PhysicalSize::new(2880, 1650),
        };
        let size = PhysicalSize::new(832, 1360);
        let at = |x| Some(PhysicalPosition::new(x, -1040.0));
        assert_eq!(origin(&area, 2.0, None, size), (-848, -1004));
        assert_eq!(origin(&area, 2.0, at(-32.0), size), (-848, -1004));
        assert_eq!(origin(&area, 2.0, at(-1440.0), size), (-1856, -1004));
        assert_eq!(origin(&area, 2.0, at(-2879.0), size), (-2864, -1004));
    }

    #[test]
    fn native_title_respects_rounding_and_removes_old_pins() {
        let icon = Tray {
            state: TrayState::Attention,
            left: None,
            severity: None,
            unsure: true,
        };
        for (left, title) in [(100.0, "100%"), (43.99, "43%"), (0.8, "<1%"), (0.0, "0%")] {
            let (glyph, text) = menu_reading(icon, true, Some(left));
            assert_eq!(glyph.left, Some(left));
            assert_eq!(glyph.state == TrayState::Empty, left == 0.0);
            assert_eq!(text.as_deref(), Some(title));
        }
        assert_eq!(menu_reading(icon, true, None), (icon, Some("—".into())));
        assert_eq!(menu_reading(icon, false, None), (icon, None));
    }
}

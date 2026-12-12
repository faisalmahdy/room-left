// No console window behind the tray app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alerts;
mod display;
mod engine;
mod exec;
mod tray;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use roomleft_core::view::{Tray, TrayState, View};
use roomleft_core::ProviderId;
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow,
    WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use engine::Engine;

const FLYOUT: &str = "flyout";
const TRAY: &str = "roomleft";
/// Flyout width in logical pixels. The height follows the content.
const WIDTH: f64 = 416.0;
const MAX_HEIGHT: f64 = 680.0;

/// Where the flyout opens, and when it last closed.
struct Flyout {
    anchor: Mutex<Option<PhysicalPosition<f64>>>,
    hidden_at: Mutex<Option<Instant>>,
    /// Mini view stays visible while working in another app.
    mini: AtomicBool,
    pinned: bool,
}

#[derive(Serialize)]
struct Preferences {
    visible: bool,
    display: display::Display,
    interval_secs: u64,
    autostart: bool,
    version: String,
    apps: Vec<App>,
}

/// One provider on the settings screen.
#[derive(Serialize)]
struct App {
    id: ProviderId,
    name: &'static str,
    cli: &'static str,
    tracked: bool,
    installed: bool,
}

#[tauri::command]
fn get_view(engine: State<'_, Arc<Engine>>) -> View {
    engine.view()
}

#[tauri::command]
fn check_now(engine: State<'_, Arc<Engine>>, provider: Option<ProviderId>) {
    engine.check_now(provider);
}

#[tauri::command]
fn set_tracked(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    provider: ProviderId,
    tracked: bool,
) -> Result<(), String> {
    engine.set_tracked(provider, tracked)?;
    refresh_tray(&app);
    Ok(())
}

#[tauri::command]
fn set_display(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    display: display::Display,
) -> Result<(), String> {
    let old = engine.settings().display;
    let refresh = old.tray != display.tray || old.alerts != display.alerts;
    engine.set_display(display)?;
    if refresh {
        refresh_tray(&app);
    }
    Ok(())
}

#[tauri::command]
fn drag(window: WebviewWindow) {
    let _ = window.start_dragging();
}

#[tauri::command]
fn get_history(engine: State<'_, Arc<Engine>>, provider: ProviderId) -> Vec<engine::Series> {
    engine.history(provider)
}

#[tauri::command]
fn get_preferences(app: AppHandle, engine: State<'_, Arc<Engine>>) -> Preferences {
    let settings = engine.settings();
    Preferences {
        visible: app.get_webview_window(FLYOUT).is_some_and(|w| w.is_visible().unwrap_or(false)),
        interval_secs: settings.interval_secs,
        display: settings.display,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        version: app.package_info().version.to_string(),
        apps: ProviderId::ALL
            .iter()
            .map(|id| App {
                id: *id,
                name: id.name(),
                cli: id.cli(),
                tracked: !settings.off.contains(id),
                installed: exec::find_cli(*id).is_some(),
            })
            .collect(),
    }
}

#[tauri::command]
fn set_interval(engine: State<'_, Arc<Engine>>, secs: u64) -> Result<(), String> {
    engine.set_interval(secs)
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let launcher = app.autolaunch();
    if enabled { launcher.enable() } else { launcher.disable() }.map_err(|e| e.to_string())?;
    launcher.is_enabled().map_err(|e| e.to_string())
}

/// The page reports its content height; the window takes it, up to what fits on screen.
#[tauri::command]
fn fit(app: AppHandle, window: WebviewWindow, height: f64, mini: bool) {
    let was_mini = app.state::<Flyout>().mini.swap(mini, Ordering::Relaxed);
    let scale = window.scale_factor().unwrap_or(1.0);
    let room = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.work_area().size.height as f64 / m.scale_factor() - 32.0)
        .unwrap_or(MAX_HEIGHT);
    let height = height.clamp(48.0, room.clamp(48.0, MAX_HEIGHT));
    let _ = window.set_size(LogicalSize::new(WIDTH, height));
    // Placed from the size just asked for: the resize may not have landed yet.
    let size = PhysicalSize::new((WIDTH * scale).round() as u32, (height * scale).round() as u32);
    if !mini || !was_mini {
        place(&app, &window, size);
    }
}

#[tauri::command]
fn hide(app: AppHandle, window: WebviewWindow) {
    let _ = window.hide();
    mark_hidden(&app);
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

fn mark_hidden(app: &AppHandle) {
    *app.state::<Flyout>().hidden_at.lock().unwrap() = Some(Instant::now());
    let _ = app.emit("roomleft://hidden", ());
}

fn show_flyout(app: &AppHandle, anchor: Option<PhysicalPosition<f64>>) {
    let Some(window) = app.get_webview_window(FLYOUT) else { return };
    if let Some(anchor) = anchor {
        *app.state::<Flyout>().anchor.lock().unwrap() = Some(anchor);
    }
    if let Ok(size) = window.inner_size() {
        place(app, &window, size);
    }
    let _ = window.show();
    let _ = window.set_focus();
    let _ = app.emit("roomleft://shown", ());
}

fn toggle_flyout(app: &AppHandle, at: PhysicalPosition<f64>) {
    let Some(window) = app.get_webview_window(FLYOUT) else { return };
    if window.is_visible().unwrap_or(false) {
        if app.state::<Flyout>().mini.load(Ordering::Relaxed) {
            show_flyout(app, Some(at));
            return;
        }
        let _ = window.hide();
        mark_hidden(app);
        return;
    }
    // Pressing the tray icon takes focus from an open flyout, which closes it.
    // The release of that same click must not open it again.
    let just_closed = app
        .state::<Flyout>()
        .hidden_at
        .lock()
        .unwrap()
        .is_some_and(|at| at.elapsed() < Duration::from_millis(300));
    if !just_closed {
        show_flyout(app, Some(at));
    }
}

/// Puts the flyout beside the tray: centred on the click, against the edge of the
/// work area the taskbar is on, and always fully on screen. `size` is the size of
/// what is visible, the window's client area.
fn place(app: &AppHandle, window: &WebviewWindow, size: PhysicalSize<u32>) {
    let anchor = *app.state::<Flyout>().anchor.lock().unwrap();
    let monitor = anchor
        .and_then(|a| app.monitor_from_point(a.x, a.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else { return };
    let area = monitor.work_area();
    let margin = (12.0 * monitor.scale_factor()).round() as i32;
    let (left, top) = (area.position.x, area.position.y);
    let (right, bottom) = (left + area.size.width as i32, top + area.size.height as i32);
    let (width, height) = (size.width as i32, size.height as i32);
    // With no click to go by, use the corner where the tray usually sits.
    let (ax, ay) = anchor.map(|a| (a.x as i32, a.y as i32)).unwrap_or((right, bottom));
    let x = (ax - width / 2).clamp(left + margin, (right - width - margin).max(left + margin));
    let y = if ay >= (top + bottom) / 2 { bottom - height - margin } else { top + margin };
    // Windows keeps an invisible resize border on the left and right of the
    // window (and the bottom, which needs no correction here because positions
    // are given by the top-left corner). Shift left by that border so the visible
    // edge, not the invisible one, sits on the margin.
    let border = match (window.outer_size(), window.inner_size()) {
        (Ok(outer), Ok(inner)) => (outer.width.saturating_sub(inner.width) / 2) as i32,
        _ => 0,
    };
    let _ = window.set_position(PhysicalPosition::new(x - border, y));
}

fn tray_image(app: &AppHandle, tray: &Tray, number: Option<f64>) -> Image<'static> {
    let scale = app.primary_monitor().ok().flatten().map(|m| m.scale_factor()).unwrap_or(1.0);
    let size = ((16.0 * scale).round() as u32).clamp(16, 64);
    let light = tray::taskbar_is_light();
    let pixels = match number {
        Some(left) => tray::number(left, size, light),
        None => tray::render(tray, size, light),
    };
    Image::new_owned(pixels, size, size)
}

fn refresh_tray(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY) else { return };
    let engine = app.state::<Arc<Engine>>();
    let view = engine.view();
    let display = engine.settings().display;
    app.state::<Mutex<alerts::Alerts>>().lock().unwrap().update(app, &view, display.alerts);
    let (icon, number, tooltip) = display::tray_content(&view, display.tray.as_ref());
    let _ = tray.set_icon(Some(tray_image(app, &icon, number)));
    let _ = tray.set_tooltip(Some(tooltip));
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", "Open Room Left").build(app)?;
    let check = MenuItemBuilder::with_id("check", "Check now").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit Room Left").build(app)?;
    let menu = MenuBuilder::new(app).items(&[&open, &check]).separator().item(&quit).build()?;
    let loading = Tray { state: TrayState::Loading, left: None, severity: None, unsure: false };
    TrayIconBuilder::with_id(TRAY)
        .icon(tray_image(app, &loading, None))
        .tooltip("Room Left")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_flyout(app, None),
            "check" => app.state::<Arc<Engine>>().check_now(None),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = event
            {
                toggle_flyout(tray.app_handle(), position);
            }
        })
        .build(app)?;
    Ok(())
}

fn main() {
    let pinned = std::env::args().any(|a| a == "--pin");
    let show = pinned || !std::env::args().any(|a| a == "--quiet");

    tauri::Builder::default()
        // A second launch opens the first one's flyout instead of starting twice.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_flyout(app, None)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--quiet"])))
        .plugin(tauri_plugin_notification::init())
        .manage(Mutex::new(alerts::Alerts::default()))
        .manage(Flyout {
            anchor: Mutex::new(None),
            hidden_at: Mutex::new(None),
            mini: AtomicBool::new(false),
            pinned,
        })
        .invoke_handler(tauri::generate_handler![
            get_view,
            check_now,
            get_preferences,
            get_history,
            set_tracked,
            set_display,
            drag,
            set_interval,
            set_autostart,
            fit,
            hide,
            quit
        ])
        .setup(move |app| {
            let engine = Engine::load(app.path().app_data_dir()?);
            app.manage(engine.clone());
            build_tray(app.handle())?;
            refresh_tray(app.handle());

            // The engine runs for the life of the app, window or no window.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(engine.run(move || {
                refresh_tray(&handle);
                let _ = handle.emit("roomleft://changed", ());
            }));

            // Countdowns, staleness and passed resets change with time alone.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    refresh_tray(&handle);
                }
            });

            if show {
                show_flyout(app.handle(), None);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != FLYOUT {
                return;
            }
            match event {
                WindowEvent::Focused(false)
                    if !window.state::<Flyout>().pinned
                        && !window.state::<Flyout>().mini.load(Ordering::Relaxed) =>
                {
                    let _ = window.hide();
                    mark_hidden(window.app_handle());
                }
                // Closing the flyout hides it. Room Left quits from the tray menu.
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = window.hide();
                    mark_hidden(window.app_handle());
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!())
        .expect("Room Left could not start");
}

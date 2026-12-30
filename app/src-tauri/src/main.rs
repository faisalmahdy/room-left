// No console window behind the tray app in release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod alerts;
mod console;
mod devices;
mod display;
mod engine;
mod exec;
#[cfg(target_os = "macos")]
mod macos;
mod place;
mod tray;
mod widget;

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
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use engine::Engine;
use engine::higgsfield::{Action as CreditAction, Status as CreditStatus};
#[cfg(windows)]
use console::comet;
use widget::{Corner, Mode};

const FLYOUT: &str = "flyout";
const TRAY: &str = "roomleft";

/// Where the flyout opens, and when it last closed.
struct Flyout {
    anchor: Mutex<Option<PhysicalPosition<f64>>>,
    hidden_at: Mutex<Option<Instant>>,
    mode: Mutex<Mode>,
    dragging: AtomicBool,
    /// The first page can load after the native open request.
    opening: Mutex<Option<&'static str>>,
    pinned: bool,
}

#[derive(Serialize)]
struct Preferences {
    platform: &'static str,
    opening: Option<&'static str>,
    display: display::Display,
    subscriptions: engine::subscriptions::Schedules,
    console_balance: Option<console::Balance>,
    claude_resets: Option<console::resets::ResetSnapshot>,
    #[cfg(windows)]
    console_sync: comet::SyncStatus,
    #[cfg(not(windows))]
    console_sync: serde_json::Value,
    interval_secs: u64,
    devices_auto: bool,
    devices: Option<devices::Link>,
    #[cfg(any(windows, target_os = "macos"))]
    device_list: devices::list::DeviceList,
    autostart: bool,
    version: String,
    apps: Vec<App>,
}

/// One provider on the settings screen.
#[derive(Serialize)]
struct App {
    id: ProviderId,
    name: String,
    label: Option<String>,
    signed_in: Option<bool>,
    cli: &'static str,
    sign_in: &'static str,
    tracked: bool,
    installed: bool,
}

/// The view, with the notes that belong to the person and not to any reading.
#[derive(Serialize)]
struct Page {
    #[serde(flatten)]
    view: View,
    notes: place::Notes,
    higgsfield: CreditStatus,
}

#[tauri::command]
fn get_view(engine: State<'_, Arc<Engine>>) -> Page {
    Page { view: engine.view(), notes: engine.settings().notes, higgsfield: engine.higgsfield_status() }
}

#[tauri::command]
fn connect_higgsfield(engine: State<'_, Arc<Engine>>) -> Result<CreditStatus, String> {
    engine.higgsfield_action(CreditAction::Connect)
}

#[tauri::command]
fn login_higgsfield(engine: State<'_, Arc<Engine>>) -> Result<CreditStatus, String> {
    engine.higgsfield_action(CreditAction::Login)
}

#[tauri::command]
fn refresh_higgsfield(engine: State<'_, Arc<Engine>>) -> Result<CreditStatus, String> {
    engine.higgsfield_action(CreditAction::Refresh)
}

#[tauri::command]
fn disconnect_higgsfield(app: AppHandle, engine: State<'_, Arc<Engine>>) -> Result<CreditStatus, String> {
    let status = engine.higgsfield_action(CreditAction::Disconnect)?;
    let _ = app.emit("roomleft://changed", ());
    Ok(status)
}

#[tauri::command]
fn set_note(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    provider: ProviderId,
    text: String,
) -> Result<(), String> {
    engine.set_note(provider, &text)?;
    // A note written after the app came back is handed over straight away.
    refresh_tray(&app);
    let _ = app.emit("roomleft://changed", ());
    Ok(())
}

#[tauri::command]
fn check_now(engine: State<'_, Arc<Engine>>, provider: Option<ProviderId>) {
    engine.check_now(provider);
}

fn accounts_changed(app: &AppHandle) {
    refresh_tray(app);
    let _ = app.emit("roomleft://changed", ());
}

#[tauri::command]
fn add_account(app: AppHandle, engine: State<'_, Arc<Engine>>, provider: ProviderId, label: String) -> Result<ProviderId, String> {
    let id = engine.add_account(provider, &label)?;
    accounts_changed(&app);
    Ok(id)
}

#[tauri::command]
fn rename_account(app: AppHandle, engine: State<'_, Arc<Engine>>, provider: ProviderId, label: String) -> Result<(), String> {
    engine.rename_account(provider, &label)?;
    accounts_changed(&app);
    Ok(())
}

#[tauri::command]
fn remove_account(app: AppHandle, engine: State<'_, Arc<Engine>>, provider: ProviderId) -> Result<(), String> {
    engine.remove_account(provider)?;
    accounts_changed(&app);
    Ok(())
}

#[tauri::command]
async fn login_account(app: AppHandle, engine: State<'_, Arc<Engine>>, provider: ProviderId) -> Result<(), String> {
    let result = engine.login_account(provider).await;
    accounts_changed(&app);
    result
}

#[tauri::command]
fn set_tracked(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    provider: ProviderId,
    tracked: bool,
) -> Result<(), String> {
    engine.set_tracked(provider, tracked)?;
    #[cfg(windows)]
    if provider == ProviderId::Claude {
        comet::tracking_changed(&app);
    }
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
    let refresh = old.tray != display.tray
        || old.alerts != display.alerts
        || old.alerts_off != display.alerts_off;
    engine.set_display(display)?;
    if refresh {
        refresh_tray(&app);
    }
    Ok(())
}

#[tauri::command]
fn drag(window: WebviewWindow, state: State<'_, Flyout>) {
    if state.mode.lock().unwrap().compact() {
        state.dragging.store(true, Ordering::Relaxed);
        let _ = window.start_dragging();
    }
}

// Windows posts the drag request asynchronously. Read the final position once
// when leaving this layout, never for every pixel of a drag or a page resize.
fn remember_drag(app: &AppHandle, window: &WebviewWindow) {
    if !app.state::<Flyout>().dragging.swap(false, Ordering::Relaxed) {
        return;
    }
    if let (Ok(origin), Ok(size), Ok(Some(monitor))) =
        (window.inner_position(), window.inner_size(), window.current_monitor())
    {
        let corner = Corner::capture(origin, size, monitor.work_area());
        #[cfg(target_os = "macos")]
        let corner = corner.scaled(1.0 / monitor.scale_factor());
        let _ = app.state::<Arc<Engine>>().set_widget_position(corner);
    }
}

#[tauri::command]
fn get_history(engine: State<'_, Arc<Engine>>, provider: ProviderId) -> Vec<engine::Series> {
    engine.history(provider)
}

#[tauri::command]
fn get_preferences(app: AppHandle, engine: State<'_, Arc<Engine>>) -> Preferences {
    let settings = engine.settings();
    let apps = settings.accounts.ids().into_iter().map(|id| App {
        id,
        name: settings.accounts.name(id),
        label: settings.accounts.label(id).map(str::to_owned),
        signed_in: engine.signed_in(id),
        cli: id.cli(),
        sign_in: id.sign_in(),
        tracked: !settings.off.contains(&id),
        installed: exec::find_cli(id).is_some(),
    }).collect();
    Preferences {
        platform: std::env::consts::OS,
        opening: *app.state::<Flyout>().opening.lock().unwrap(),
        interval_secs: settings.interval_secs,
        devices_auto: settings.devices_auto,
        devices: settings.devices,
        #[cfg(any(windows, target_os = "macos"))]
        device_list: settings.device_list,
        display: settings.display,
        subscriptions: settings.subscriptions,
        console_balance: settings.console_balance,
        claude_resets: settings.claude_resets,
        #[cfg(windows)]
        console_sync: comet::status(&app),
        #[cfg(not(windows))]
        console_sync: serde_json::json!({
            "available": false, "enabled": false, "phase": "off", "usage_open": false
        }),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        version: app.package_info().version.to_string(),
        apps,
    }
}

#[tauri::command]
fn set_interval(_app: AppHandle, engine: State<'_, Arc<Engine>>, secs: u64) -> Result<(), String> {
    engine.set_interval(secs)?;
    #[cfg(windows)]
    comet::interval_changed(&_app);
    Ok(())
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let launcher = app.autolaunch();
    if enabled { launcher.enable() } else { launcher.disable() }.map_err(|e| e.to_string())?;
    launcher.is_enabled().map_err(|e| e.to_string())
}

/// The page reports its content height; the window takes it, up to what fits on screen.
#[tauri::command]
fn fit(app: AppHandle, window: WebviewWindow, height: f64, mode: Mode, api: bool) {
    let state = app.state::<Flyout>();
    remember_drag(&app, &window);
    *state.mode.lock().unwrap() = mode;
    #[cfg(not(target_os = "macos"))]
    let anchor = *state.anchor.lock().unwrap();
    #[cfg(target_os = "macos")]
    let anchor = macos::menu_center(&app);
    let corner = if mode == Mode::Tray {
        None
    } else {
        app.state::<Arc<Engine>>().settings().widget_position
    };
    let monitor = corner
        .map(|c| (c.x as f64, c.y as f64))
        .or_else(|| anchor.map(|a| (a.x, a.y)))
        .and_then(|(x, y)| app.monitor_from_point(x, y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let scale = monitor.scale_factor();
        let room = monitor.work_area().size.height as f64 / scale - 32.0;
        let (width, height) = mode.size(height, room, api);
        let size =
            PhysicalSize::new((width * scale).round() as u32, (height * scale).round() as u32);
        #[cfg(target_os = "macos")]
        {
            // AppKit resizes about the bottom edge. Size first and use points
            // so moving from a Retina display to a 1× display keeps the width.
            let (x, y) = match corner {
                Some(c) => c.scaled(scale).place(size, monitor.work_area()),
                None => macos::origin(monitor.work_area(), scale, anchor.map(|a| a.to_physical(scale)), size),
            };
            let _ = window.set_size(tauri::LogicalSize::new(width, height));
            let _ = window.set_position(PhysicalPosition::new(x, y).to_logical::<f64>(scale));
        }
        #[cfg(not(target_os = "macos"))]
        {
            place(&window, &monitor, anchor, corner, size);
            let _ = window.set_size(size);
        }
    }
    let opening = state.opening.lock().unwrap().take();
    if opening.is_some() {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn hide(app: AppHandle) {
    hide_flyout(&app);
}

#[tauri::command]
fn quit(app: AppHandle) {
    if let Some(window) = app.get_webview_window(FLYOUT) {
        remember_drag(&app, &window);
    }
    app.exit(0);
}

fn hide_flyout(app: &AppHandle) {
    let Some(window) = app.get_webview_window(FLYOUT) else { return };
    let state = app.state::<Flyout>();
    remember_drag(app, &window);
    *state.opening.lock().unwrap() = None;
    *state.hidden_at.lock().unwrap() = Some(Instant::now());
    let _ = window.hide();
    let _ = app.emit("roomleft://hidden", ());
}

fn dismiss(app: &AppHandle) {
    let state = app.state::<Flyout>();
    let mode = *state.mode.lock().unwrap();
    if mode == Mode::Expanded {
        *state.hidden_at.lock().unwrap() = Some(Instant::now());
        let _ = app.emit("roomleft://collapse", ());
    } else if mode == Mode::Tray {
        hide_flyout(app);
    }
}

#[cfg(windows)]
fn dismiss_after_focus_change(window: &tauri::Window) {
    // WebView2 may briefly take focus from its host window when moving
    // between controls. Check the foreground window after the handoff.
    if window.state::<Flyout>().mode.lock().unwrap().compact() {
        return;
    }
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(80)).await;
        let Ok(hwnd) = window.hwnd() else { return };
        // SAFETY: GetForegroundWindow takes no pointers or owned resources.
        let foreground = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        if foreground != hwnd.0 && window.is_visible().unwrap_or(false) {
            dismiss(window.app_handle());
        }
    });
}

fn show_flyout(app: &AppHandle, anchor: Option<PhysicalPosition<f64>>, page: &'static str) {
    let state = app.state::<Flyout>();
    if let Some(anchor) = anchor {
        *state.anchor.lock().unwrap() = Some(anchor);
    }
    *state.opening.lock().unwrap() = Some(page);
    let _ = app.emit("roomleft://shown", page);
}

fn toggle_flyout(app: &AppHandle, at: PhysicalPosition<f64>) {
    let Some(window) = app.get_webview_window(FLYOUT) else { return };
    // Pressing the tray icon takes focus from an open flyout, which closes it.
    // The release of that same click must not open it again.
    let just_closed = app
        .state::<Flyout>()
        .hidden_at
        .lock()
        .unwrap()
        .is_some_and(|at| at.elapsed() < Duration::from_millis(300));
    if just_closed {
        return;
    }
    let mode = *app.state::<Flyout>().mode.lock().unwrap();
    if window.is_visible().unwrap_or(false) && !mode.compact() {
        dismiss(app);
    } else {
        show_flyout(app, Some(at), "overview");
    }
}

/// Puts the flyout beside the tray: centred on the click, against the edge of the
/// work area the taskbar is on, and always fully on screen. `size` is the size of
/// what is visible, the window's client area.
#[cfg(not(target_os = "macos"))]
fn place(
    window: &WebviewWindow,
    monitor: &tauri::Monitor,
    anchor: Option<PhysicalPosition<f64>>,
    corner: Option<Corner>,
    size: PhysicalSize<u32>,
) {
    let area = monitor.work_area();
    let margin = (12.0 * monitor.scale_factor()).round() as i32;
    let (left, top) = (area.position.x, area.position.y);
    let (right, bottom) = (left + area.size.width as i32, top + area.size.height as i32);
    let (width, height) = (size.width as i32, size.height as i32);
    // With no click to go by, use the corner where the tray usually sits.
    let (ax, ay) = anchor.map(|a| (a.x as i32, a.y as i32)).unwrap_or((right, bottom));
    let x = (ax - width / 2).clamp(left + margin, (right - width - margin).max(left + margin));
    let y = if ay >= (top + bottom) / 2 { bottom - height - margin } else { top + margin };
    let (x, y) = corner.map(|c| c.place(size, area)).unwrap_or((x, y));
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
    let size = if cfg!(target_os = "macos") {
        // AppKit limits template images to 22 points. Always supply the
        // Retina backing pixels, including when the primary display is 1×.
        44
    } else {
        let scale = app.primary_monitor().ok().flatten().map(|m| m.scale_factor()).unwrap_or(1.0);
        ((16.0 * scale).round() as u32).clamp(16, 64)
    };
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
    let mode = alerts::Mode::of(display.alerts_off, display.alerts);
    let returned = engine.settle_notes(&view);
    app.state::<Mutex<alerts::Alerts>>().lock().unwrap().update(app, &view, mode, &returned);
    if !returned.is_empty() {
        let _ = app.emit("roomleft://changed", ());
    }
    let (icon, number, tooltip) = display::tray_content(&view, display.tray.as_ref());
    #[cfg(target_os = "macos")]
    let (icon, number) = {
        let (glyph, title) = macos::menu_reading(icon, display.tray.is_some(), number);
        let _ = tray.set_title(title);
        (glyph, None)
    };
    let _ = tray.set_icon_templated(Some(tray_image(app, &icon, number)));
    let _ = tray.set_tooltip(Some(tooltip));
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", "Open Room Left").build(app)?;
    let widget = MenuItemBuilder::with_id("widget", "Show desktop widget").build(app)?;
    let check = MenuItemBuilder::with_id("check", "Check now").build(app)?;
    let exit = MenuItemBuilder::with_id("quit", "Quit Room Left").build(app)?;
    let devices = if cfg!(target_os = "macos") {
        "Devices · CPU, memory and storage"
    } else {
        "Devices · Memory and storage"
    };
    let menu = MenuBuilder::new(app).items(&[&open, &widget, &check]).text("devices", devices);
    #[cfg(target_os = "macos")]
    let menu = menu.separator().text("resets", "Credits && Resets").text("settings", "Settings…");
    let menu = menu.separator().item(&exit).build()?;
    let loading = Tray { state: TrayState::Loading, left: None, severity: None, unsure: false };
    TrayIconBuilder::with_id(TRAY)
        .icon_templated(tray_image(app, &loading, None))
        .autosave_name("io.github.faisalmahdy.sisa.menu")
        .tooltip("Room Left")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_flyout(app, None, "overview"),
            "widget" => show_flyout(app, None, "widget"),
            "devices" => show_flyout(app, None, "devices"),
            "resets" => show_flyout(app, None, "resets"),
            "settings" => show_flyout(app, None, "settings"),
            "check" => app.state::<Arc<Engine>>().check_now(None),
            "quit" => quit(app.clone()),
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

/// Where Tauri keeps this app's data, worked out without starting Tauri.
fn data_dir() -> Option<std::path::PathBuf> {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).ok()?;
    let id = conf.get("identifier")?.as_str()?;
    // Use the same resolver as Tauri's app_data_dir, including Application
    // Support on macOS. Do not initialize AppKit for a shell status query.
    Some(dirs::data_dir()?.join(id))
}

/// `roomleft --status` prints one line from the last saved readings and exits.
/// It never starts a check, opens a window or wakes the running app.
fn print_status() {
    let line = data_dir()
        .and_then(|dir| engine::saved_view(&dir, chrono::Utc::now(), *chrono::Local::now().offset()))
        .map(|view| roomleft_core::view::status_line(&view))
        .unwrap_or_else(|| "Room Left: no saved readings yet".into());
    exec::say(&line);
}

fn main() {
    if std::env::args().any(|a| a == "--status") {
        return print_status();
    }
    if std::env::args().any(|a| a == "--capacity") {
        // Read only. Only --all consults Tailscale and a previously selected server.
        let all = std::env::args().any(|a| a == "--all");
        let server = if all { data_dir().and_then(|dir| engine::saved_device_server(&dir)) } else { None };
        let json = tauri::async_runtime::block_on(devices::capacity_json(all, server));
        return exec::say(&json.to_string());
    }
    let pinned = std::env::args().any(|a| a == "--pin");
    let widget = std::env::args().any(|a| a == "--widget");
    let opening = if widget { "widget" } else if cfg!(windows) && std::env::args().any(|a| a == "--overview-widget") {
        "overview-widget"
    } else if std::env::args().any(|a| a == "--devices") {
        "devices"
    } else { "overview" };
    let show = widget || pinned || !std::env::args().any(|a| a == "--quiet");

    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(show);
    builder
        // A second launch opens the first one's flyout instead of starting twice.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let widget = args.iter().any(|a| a == "--widget");
            if !widget && args.iter().any(|a| a == "--quiet") {
                return;
            }
            let page = if widget { "widget" } else if cfg!(windows) && args.iter().any(|a| a == "--overview-widget") {
                "overview-widget"
            } else if args.iter().any(|a| a == "--devices") {
                "devices"
            } else { "overview" };
            show_flyout(app, None, page);
        }))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--quiet"])))
        .plugin(tauri_plugin_notification::init())
        .manage(Mutex::new(alerts::Alerts::default()))
        .manage(Flyout {
            anchor: Mutex::new(None),
            hidden_at: Mutex::new(None),
            mode: Mutex::new(Mode::Tray),
            dragging: AtomicBool::new(false),
            opening: Mutex::new(show.then_some(opening)),
            pinned,
        })
        .invoke_handler(tauri::generate_handler![
            devices::get_capacity,
            devices::activity::get_activity,
            devices::activity::get_load,
            devices::get_devices,
            #[cfg(any(windows, target_os = "macos"))]
            devices::list::discover_devices,
            #[cfg(any(windows, target_os = "macos"))]
            devices::list::edit_device_list,
            devices::set_devices_auto,
            devices::connect_devices,
            devices::manage_capacity,
            console::open_claude_console,
            #[cfg(windows)]
            console::resets::sync_claude_resets,
            #[cfg(target_os = "macos")]
            console::paste::import_claude_resets,
            #[cfg(target_os = "macos")]
            console::paste::import_claude_credits,
            #[cfg(target_os = "macos")]
            console::paste::clear_claude_credits,
            console::resets::clear_claude_resets,
            #[cfg(windows)]
            comet::sync_claude_credits,
            #[cfg(windows)]
            comet::clear_claude_credits,
            #[cfg(windows)]
            comet::set_console_auto,
            get_view,
            connect_higgsfield,
            login_higgsfield,
            refresh_higgsfield,
            disconnect_higgsfield,
            engine::subscriptions::set_subscription_date,
            set_note,
            check_now,
            get_preferences,
            add_account,
            rename_account,
            remove_account,
            login_account,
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
            #[cfg(target_os = "macos")]
            {
                use tauri_plugin_notification::NotificationExt;
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                let handle = app.handle().clone();
                app.notification().on_action(move |_| show_flyout(&handle, None, "overview"))?;
            }
            let engine = Engine::load_with_accounts(
                app.path().app_data_dir()?,
                app.path().app_local_data_dir()?,
            );
            app.manage(engine.clone());
            // A local setup can opt into a single check without changing the
            // refresh schedule or starting any browser login on launch.
            if std::env::args().any(|arg| arg == "--connect-higgsfield") {
                engine.higgsfield_action(CreditAction::Connect).map_err(std::io::Error::other)?;
            }
            let devices = Arc::new(devices::Monitor::default());
            app.manage(devices.clone());
            tauri::async_runtime::spawn(devices.run(engine.clone()));
            #[cfg(windows)]
            comet::start(app.handle());
            build_tray(app.handle())?;
            refresh_tray(app.handle());

            #[cfg(target_os = "macos")]
            {
                let handle = app.handle().clone();
                macos::on_wake(move || {
                    handle.state::<Arc<Engine>>().resumed();
                    handle.state::<Arc<devices::Monitor>>().resumed();
                    refresh_tray(&handle);
                    let _ = handle.emit("roomleft://changed", ());
                });
            }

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

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != FLYOUT {
                return;
            }
            match event {
                // The initially hidden WebView can lose focus during setup.
                // That event must not cancel an outstanding launch request.
                WindowEvent::Focused(false)
                    if !window.state::<Flyout>().pinned && window.is_visible().unwrap_or(false) =>
                {
                    #[cfg(windows)]
                    dismiss_after_focus_change(window);
                    #[cfg(not(windows))]
                    dismiss(window.app_handle());
                }
                // Closing the flyout hides it. Room Left quits from the tray menu.
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    hide_flyout(window.app_handle());
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("Room Left could not start")
        .run(|_app, _event| {
            // Finder sends a reopen event rather than launching a second process.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show_flyout(_app, None, "overview");
            }
        });
}

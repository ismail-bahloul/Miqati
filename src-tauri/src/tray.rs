//! System Tray + window positioning.
//!
//! The widget "lives" in the taskbar via a tray icon. A left-click toggles the
//! compact window; the tooltip shows the current countdown. On show, the window
//! is (re)positioned near the taskbar / tray so it feels docked to the bar.

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

use crate::{config, AppState, MAIN_WINDOW};

/// Localized tray-menu labels.
#[derive(Clone, Copy)]
pub(crate) struct TrayStrings {
    pub(crate) show: &'static str,
    pub(crate) reset: &'static str,
    pub(crate) quit: &'static str,
}

pub(crate) fn tray_strings(lang: &str) -> TrayStrings {
    match lang {
        "en" => TrayStrings {
            show: "Show / Hide",
            reset: "Reset position",
            quit: "Quit",
        },
        "ar" => TrayStrings {
            show: "إظهار / إخفاء",
            reset: "إعادة تعيين الموضع",
            quit: "خروج",
        },
        _ => TrayStrings {
            show: "Afficher / Masquer",
            reset: "Réinitialiser la position",
            quit: "Quitter",
        },
    }
}

/// (Re)build the tray menu in the given language. Called once at startup and
/// again whenever the language changes, so the tray follows the app setting
/// instead of staying in the hard-coded language.
pub fn apply_tray_menu(app: &tauri::AppHandle, lang: &str) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};

    // On Linux the tray may be a StatusNotifierItem we own (see
    // `linux_tray`), which keeps its own localized labels.
    #[cfg(target_os = "linux")]
    crate::linux_tray::set_language(lang);

    let t = tray_strings(lang);
    let show = MenuItem::with_id(app, "show", t.show, true, None::<&str>)?;
    let reset = MenuItem::with_id(app, "reset", t.reset, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", t.quit, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &reset, &quit])?;
    if let Some(tray) = app.tray_by_id("salaat-tray") {
        tray.set_menu(Some(menu))?;
    }
    Ok(())
}

/// Build the tray icon (left-click toggles the main window).
pub fn build(app: &tauri::App) -> tauri::Result<()> {
    // On Linux, Tauri's GTK tray backend (libappindicator) never reports
    // clicks: the desktop opens the menu instead, so left-clicking the icon
    // cannot toggle the widget. Prefer our own StatusNotifierItem, which does
    // receive `Activate` (left click) and exposes the same menu.
    #[cfg(target_os = "linux")]
    if crate::linux_tray::build(app) {
        position_main_window(app.handle());
        return Ok(());
    }

    build_gtk_tray(app)?;

    // Set the menu in the configured language.
    let lang = app.state::<AppState>().cfg().language.clone();
    apply_tray_menu(app.handle(), &lang)?;

    // Dock the main window near the taskbar right away on startup.
    position_main_window(app.handle());

    Ok(())
}

/// Tauri's cross-platform tray icon (appindicator on Linux, where click events
/// are unavailable; used as a fallback when no SNI host is reachable).
fn build_gtk_tray(app: &tauri::App) -> tauri::Result<()> {
    tauri::tray::TrayIconBuilder::with_id("salaat-tray")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Miqati")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => toggle_main(app),
            "reset" => reset_position(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Show/hide the main window with a fade, repositioning it near the bar when
/// shown. The frontend plays the fade and calls [`hide_window`] once it has
/// finished; a generation counter invalidates stale hide fallbacks, so a fast
/// tray double-click can never hide a freshly re-shown widget.
pub(crate) fn toggle_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };

    let state = app.state::<AppState>();
    let mut gen = state.hide_generation();
    *gen += 1;
    let my_gen = *gen;
    drop(gen);

    if window.is_visible().unwrap_or(false) {
        let _ = window.emit_to(MAIN_WINDOW, "animate-out", ());
        // Fallback if the frontend never answers (JS not loaded yet, …).
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let state = app.state::<AppState>();
            if *state.hide_generation() == my_gen {
                if let Some(w) = app.get_webview_window(MAIN_WINDOW) {
                    let _ = w.hide();
                }
            }
        });
    } else {
        let _ = window.show();
        position_main_window(app);
        // With always-on-top off the widget is a normal (HUD) window: raise it
        // above other windows on show so the tray always brings it back in
        // front, otherwise it would stay behind and seem "lost".
        if !app.state::<AppState>().cfg().always_on_top {
            #[cfg(target_os = "windows")]
            crate::win32::bring_to_front(&window);
        }
        let _ = window.emit_to(MAIN_WINDOW, "animate-in", ());
    }
}

/// Recover a lost widget (tray menu: « Réinitialiser la position »): forget
/// any dragged position, move it to a spot that is always on screen and
/// clear of both the screen edge and the taskbar, and make sure it is
/// actually visible. Re-docking a still-hidden window silently "did nothing"
/// from the user's point of view, which is why this always shows it too.
pub(crate) fn reset_position(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    {
        let state = app.state::<AppState>();
        let mut cfg = state.cfg();
        cfg.window_position = None;
        let _ = config::save(&cfg);
    }
    position_bottom_left_clear(&window);
    let _ = window.show();
    if !app.state::<AppState>().cfg().always_on_top {
        #[cfg(target_os = "windows")]
        crate::win32::bring_to_front(&window);
    }
    let _ = window.emit_to(MAIN_WINDOW, "animate-in", ());
}

/// Position the main window: use the user-saved position if any, otherwise
/// dock it near the taskbar (real bar position on Windows, bottom-right
/// fallback elsewhere).
pub fn position_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };

    // A dragged position (saved in the config) always wins. `x`/`y` are the
    // BOTTOM-RIGHT corner (logical px), so we anchor the widget to it: top-left
    // = corner - current window size. It stays put whether compact or expanded
    // (it grows up & left from the corner), and never drifts when re-shown.
    let cfg = app.state::<crate::AppState>().cfg().clone();
    if let Some(config::WindowPosition { x, y }) = cfg.window_position {
        let scale = window.scale_factor().unwrap_or(1.0);
        let size = window.outer_size().unwrap_or_default();
        let w = size.width as f64 / scale;
        let h = size.height as f64 / scale;
        let _ = window.set_position(tauri::LogicalPosition::new(x - w, y - h));
        return;
    }

    #[cfg(target_os = "windows")]
    if crate::win32::position_near_taskbar(&window) {
        return;
    }

    position_bottom_right(&window);
}

/// Generic fallback: bottom-right corner of the window's monitor, just above
/// the bar. Uses physical pixels on both sides (no DPI division — that was the
/// old bug beyond 100 % scaling).
fn position_bottom_right(window: &tauri::WebviewWindow) {
    if let Some(monitor) = window.current_monitor().ok().flatten() {
        let area = monitor.work_area();
        let win = window.outer_size().unwrap_or_default();
        let inset = 12;

        let x = (area.size.width as i32 - win.width as i32 - inset).max(0);
        let y = (area.size.height as i32 - win.height as i32 - inset).max(0);
        let _ = window.set_position(PhysicalPosition::new(
            area.position.x + x,
            area.position.y + y,
        ));
    }
}

/// Recovery spot for a lost widget: bottom-left of the monitor, with a visible
/// margin from both the screen edge and the taskbar (unlike the normal docked
/// position, which sits flush against the bar on purpose). This is reached
/// only from the tray's "Reset position", so it must never be confused with
/// where the widget normally lives.
fn position_bottom_left_clear(window: &tauri::WebviewWindow) {
    const MARGIN: f64 = 32.0;
    let Some(monitor) = window.current_monitor().ok().flatten() else {
        return;
    };
    let mon_pos = monitor.position();
    let mon_size = monitor.size();
    let win = window.outer_size().unwrap_or_default();

    // Clear the taskbar too when it sits on the bottom edge (by far the most
    // common setup); other edges fall back to the plain monitor bound, which
    // still keeps the margin from the screen edge itself.
    let monitor_bottom = (mon_pos.y + mon_size.height as i32) as f64;
    #[cfg(target_os = "windows")]
    let bottom = {
        use windows_sys::Win32::UI::Shell::ABE_BOTTOM;
        match crate::win32::taskbar_rect() {
            Some((ABE_BOTTOM, [_, top, _, _])) => top as f64,
            _ => monitor_bottom,
        }
    };
    #[cfg(not(target_os = "windows"))]
    let bottom = monitor_bottom;

    let x = mon_pos.x as f64 + MARGIN;
    let y = bottom - win.height as f64 - MARGIN;
    let _ = window.set_position(PhysicalPosition::new(x as i32, y as i32));
}

/// Re-dock the main window against the bar (frontend calls this after it
/// resizes the compact bar to the taskbar height, so the widget re-aligns).
/// Honors a saved dragged position if any.
#[tauri::command]
pub fn dock_window(app: tauri::AppHandle) {
    position_main_window(&app);
}

/// Hide the main window (called by the frontend once the fade-out has played).
#[tauri::command]
pub fn hide_window(window: tauri::WebviewWindow) -> Result<(), String> {
    let _ = window.hide();
    Ok(())
}

/// Refresh the tray tooltip (called from the frontend with the countdown).
#[tauri::command]
pub fn update_tray(app: tauri::AppHandle, tooltip: String) -> Result<(), String> {
    update_tooltip(&app, &tooltip);
    Ok(())
}

/// Update the tray icon and tooltip.
pub fn update_tooltip(app: &AppHandle, text: &str) {
    #[cfg(target_os = "linux")]
    crate::linux_tray::set_tooltip(text);

    if let Some(tray) = app.tray_by_id("salaat-tray") {
        let _ = tray.set_tooltip(Some(text));
    }
}

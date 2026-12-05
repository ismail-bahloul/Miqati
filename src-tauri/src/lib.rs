//! Miqati — Tauri backend.
//!
//! Thin Windows/UI layer. All calculation lives in [`salaat_core`].

mod commands;
mod config;
mod diag;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod linux_tray;
mod notifier;
mod tray;
#[cfg(target_os = "windows")]
mod win32;

use std::sync::Mutex;
use tauri::Manager;

/// Label of the widget (main) window, shared across modules.
pub const MAIN_WINDOW: &str = "main";

/// Application-global, mutable per-app state shared across commands.
pub struct AppState {
    /// Location + settings, read from disk and cached.
    pub cfg: Mutex<config::PrayerConfig>,
    /// Generation counter for show/hide requests (see `tray::toggle_main`).
    pub hide_gen: Mutex<u64>,
}

impl AppState {
    /// Lock the configuration, recovering from a poisoned mutex.
    ///
    /// A panic in an unrelated thread must not take the whole app down: the
    /// config is only ever replaced wholesale, so the value behind a poisoned
    /// guard is still safe to read.
    pub fn cfg(&self) -> std::sync::MutexGuard<'_, config::PrayerConfig> {
        self.cfg.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Lock the show/hide generation counter, recovering from poisoning.
    pub fn hide_generation(&self) -> std::sync::MutexGuard<'_, u64> {
        self.hide_gen.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub fn run() {
    // Record panics and background failures on disk: a Windows GUI build has
    // no console, so they would otherwise leave no trace to report.
    diag::install_panic_hook();

    // GTK cannot position toplevel windows on Wayland, and this widget's whole
    // behaviour — docking against the taskbar, growing upward from a fixed
    // bottom-right corner, restoring a dragged position — relies on
    // `set_position`. Go through XWayland when it is available unless the user
    // explicitly picked a backend.
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("DISPLAY").is_some()
    {
        std::env::set_var("GDK_BACKEND", "x11");
    }

    let cfg = config::load();
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(AppState {
            cfg: Mutex::new(cfg),
            hide_gen: Mutex::new(0),
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_config,
            commands::set_config,
            commands::open_settings,
            commands::save_window_position,
            commands::detect_location,
            commands::method_for_country,
            commands::app_version,
            commands::open_update_page,
            commands::get_taskbar_rect,
            tray::hide_window,
            tray::update_tray,
            tray::dock_window
        ])
        .setup(|app| {
            // Configured language, used for the Rust-side window/menu labels
            // (the webview localizes itself).
            let lang = app.state::<AppState>().cfg().language.clone();

            // Keep the OS autostart entry in sync with the saved setting.
            use tauri_plugin_autostart::ManagerExt;
            let autostart = app.state::<AppState>().cfg().autostart;
            let manager = app.autolaunch();
            if autostart {
                let _ = manager.enable();
            } else {
                let _ = manager.disable();
            }

            #[cfg(target_os = "linux")]
            linux::allow_compact_height(app)?;

            tray::build(app)?;

            // Pre-create the settings window hidden. Creating it lazily from a
            // command left the WebView2 child with a 0×0 size (blank window);
            // creating it here, on the main thread with its final size, avoids
            // that init race. `open_settings` only shows it.
            let settings_title = settings_window_title(&lang);
            let _ = tauri::WebviewWindowBuilder::new(
                app,
                "settings",
                tauri::WebviewUrl::App("settings.html".into()),
            )
            .title(settings_title)
            .inner_size(420.0, 460.0)
            .min_inner_size(380.0, 300.0)
            .max_inner_size(480.0, 740.0)
            .resizable(true)
            .maximizable(false)
            .visible(false)
            .build();

            // Intercept the title-bar X: hide the window instead of destroying
            // it, so reopening it stays cheap and the WebView2 keeps its size.
            if let Some(settings) = app.get_webview_window("settings") {
                let settings_for_event = settings.clone();
                settings.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = settings_for_event.hide();
                    }
                });
            }

            // Apply the saved always-on-top preference to the widget window.
            let always_on_top = app.state::<AppState>().cfg().always_on_top;
            if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                let _ = window.set_always_on_top(always_on_top);
            }

            // Start hidden in the tray if requested (tray click still shows it).
            if app.state::<AppState>().cfg().start_hidden {
                if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                    let _ = window.hide();
                }
            }

            notifier::spawn(app.handle().clone());

            #[cfg(target_os = "windows")]
            {
                if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                    win32::make_no_activate(&window);
                }
                win32::spawn_window_watcher(app.handle().clone());
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running salaat-widget");
}

/// Localized title of the settings window (its content is localized by the
/// webview itself; only the native title bar needs us).
pub(crate) fn settings_window_title(lang: &str) -> &'static str {
    match lang {
        "en" => "Settings — Miqati",
        "ar" => "الإعدادات — Miqati",
        _ => "Réglages — Miqati",
    }
}

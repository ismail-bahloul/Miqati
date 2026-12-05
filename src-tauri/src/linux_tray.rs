//! Linux tray icon implemented with the StatusNotifierItem D-Bus protocol.
//!
//! Tauri's GTK tray backend (libappindicator) never forwards clicks to the
//! application: it exposes a menu and lets the desktop open it on left click,
//! so the icon cannot toggle the widget — unlike on Windows and macOS, where
//! [`crate::tray`] receives `TrayIconEvent::Click`.
//!
//! ksni implements the KDE/freedesktop protocol directly and does deliver
//! `Activate`, which Plasma and other hosts map to a left click. The menu is
//! exposed through D-Bus as well, so right click (and the menu entries) keep
//! working exactly as before.

use std::sync::{Mutex, OnceLock};

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};
use ksni::{Icon, ToolTip, Tray as KsniTray};
use tauri::{AppHandle, Manager};

use crate::tray::{self, TrayStrings};

pub struct MiqatiTray {
    app: AppHandle,
    strings: TrayStrings,
    icon: Icon,
    tooltip: String,
}

/// Handle of the running tray service, if SNI is available on this desktop.
static TRAY: OnceLock<Handle<MiqatiTray>> = OnceLock::new();

/// Last tooltip text sent to the tray, so the per-second frontend tick does
/// not spam the D-Bus property update when only the seconds changed.
static TOOLTIP: Mutex<String> = Mutex::new(String::new());

impl KsniTray for MiqatiTray {
    fn id(&self) -> String {
        "miqati".into()
    }

    fn title(&self) -> String {
        "Miqati".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![self.icon.clone()]
    }

    fn tool_tip(&self) -> ToolTip {
        // No pixmap here on purpose: the tooltip is refreshed with the
        // countdown once a minute, and shipping the icon again would push a
        // megabyte over D-Bus each time for a thumbnail the host already has.
        ToolTip {
            title: "Miqati".into(),
            description: self.tooltip.clone(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        tray::toggle_main(&self.app);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let t = self.strings;
        vec![
            StandardItem {
                label: t.show.into(),
                activate: Box::new(|tray: &mut Self| tray::toggle_main(&tray.app)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: t.reset.into(),
                activate: Box::new(|tray: &mut Self| tray::reset_position(&tray.app)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: t.quit.into(),
                activate: Box::new(|tray: &mut Self| tray.app.exit(0)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Convert the window icon to the ARGB32 network-byte-order pixmap SNI wants.
fn tray_icon(app: &AppHandle) -> Icon {
    let Some(image) = app.default_window_icon() else {
        return Icon {
            width: 1,
            height: 1,
            data: vec![0, 0, 0, 0],
        };
    };
    let mut data = Vec::with_capacity(image.rgba().len());
    for px in image.rgba().as_chunks::<4>().0 {
        // Tauri gives RGBA; SNI expects A, R, G, B.
        data.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
    }
    Icon {
        width: image.width() as i32,
        height: image.height() as i32,
        data,
    }
}

/// Spawn the tray. Returns `false` when the desktop has no StatusNotifierItem
/// watcher, in which case the caller falls back to Tauri's GTK tray.
pub(crate) fn build(app: &tauri::App) -> bool {
    let strings = tray::tray_strings(&app.state::<crate::AppState>().cfg().language);
    let handle = app.handle().clone();
    let tray = MiqatiTray {
        icon: tray_icon(&handle),
        app: handle,
        strings,
        tooltip: String::new(),
    };
    match tray.spawn() {
        Ok(handle) => {
            let _ = TRAY.set(handle);
            true
        }
        Err(err) => {
            eprintln!("miqati: StatusNotifierItem tray unavailable ({err}); using the GTK tray");
            false
        }
    }
}

/// Refresh the localized menu after a language change.
pub(crate) fn set_language(lang: &str) {
    if let Some(handle) = TRAY.get() {
        let strings = tray::tray_strings(lang);
        handle.update(|tray| tray.strings = strings);
    }
}

/// Refresh the tray tooltip with the live countdown.
pub(crate) fn set_tooltip(text: &str) {
    let Some(handle) = TRAY.get() else {
        return;
    };
    {
        let mut current = TOOLTIP.lock().unwrap_or_else(|e| e.into_inner());
        if *current == text {
            return;
        }
        current.clear();
        current.push_str(text);
    }
    let text = text.to_string();
    handle.update(move |tray| tray.tooltip = text);
}

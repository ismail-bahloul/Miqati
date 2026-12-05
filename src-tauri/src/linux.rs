use gtk::prelude::*;
use tauri::Manager;

/// Override WebKitGTK's default 200px minimum height for the widget.
pub fn allow_compact_height(app: &tauri::App) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) else {
        return Ok(());
    };
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == crate::MAIN_WINDOW)
    else {
        return Ok(());
    };
    let (width, height) = (config.width as i32, config.height as i32);
    window.with_webview(move |platform| {
        let webview = platform.inner();
        webview.set_size_request(-1, height);
        if let Some(window) = webview.toplevel().and_downcast::<gtk::Window>() {
            window.resize(width, height);
        }
    })
}

//! Minimal local diagnostics: a small rolling log file.
//!
//! A Windows GUI build has no console, so failures the user cannot act on
//! (a geolocation provider being down, a panic in a background thread) used to
//! vanish. The log is local-only, bounded, and never uploaded.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// Only failures are written, so the file stays tiny. One rotation keeps at
/// most two files of this size.
const MAX_LOG_BYTES: u64 = 256 * 1024;

/// Serialize writes so two threads cannot interleave half-lines.
static LOCK: Mutex<()> = Mutex::new(());

fn log_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(crate::config::config_dir)
            .join("Miqati")
    }
    #[cfg(not(target_os = "windows"))]
    {
        dirs::data_local_dir()
            .unwrap_or_else(crate::config::config_dir)
            .join("Miqati")
    }
}

/// Append a timestamped line. Diagnostics must never break the app, so every
/// I/O error is ignored.
pub fn error(message: &str) {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = log_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("miqati.log");
    rotate_if_needed(&path);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z");
        let _ = writeln!(file, "{now} {message}");
    }
}

fn rotate_if_needed(path: &std::path::Path) {
    let too_big = std::fs::metadata(path)
        .map(|m| m.len() >= MAX_LOG_BYTES)
        .unwrap_or(false);
    if too_big {
        // Overwrites the previous rotation, so disk use stays bounded at
        // roughly `2 * MAX_LOG_BYTES`. Remove first: some platforms refuse to
        // rename onto an existing file.
        let backup = path.with_extension("log.1");
        let _ = std::fs::remove_file(&backup);
        let _ = std::fs::rename(path, backup);
    }
}

/// Record panics (including their location) before the default hook prints
/// them. Without this, a panic on Windows leaves no trace at all.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        error(&format!("panic: {info}"));
        default(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_keeps_disk_use_bounded() {
        let dir = std::env::temp_dir().join("miqati-diag-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("miqati.log");

        // Below the cap: nothing is moved.
        std::fs::write(&path, b"small").unwrap();
        rotate_if_needed(&path);
        assert!(path.exists());
        assert!(!dir.join("miqati.log.1").exists());

        // At the cap: the file becomes the single backup.
        std::fs::write(&path, vec![b'x'; MAX_LOG_BYTES as usize]).unwrap();
        rotate_if_needed(&path);
        assert!(!path.exists());
        assert!(dir.join("miqati.log.1").exists());

        // A second rotation replaces the backup instead of accumulating files.
        std::fs::write(&path, vec![b'y'; MAX_LOG_BYTES as usize]).unwrap();
        rotate_if_needed(&path);
        assert!(dir.join("miqati.log.1").exists());
        assert!(!dir.join("miqati.log.2").exists());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}

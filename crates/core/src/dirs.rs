//! Where the editor keeps its own files, on each system.
//!
//! | | Windows | macOS | Linux |
//! |---|---|---|---|
//! | settings | `%APPDATA%` | `~/Library/Application Support` | `$XDG_CONFIG_HOME` or `~/.config` |
//! | cache | `%LOCALAPPDATA%` | `~/Library/Caches` | `$XDG_CACHE_HOME` or `~/.cache` |
//!
//! The Windows variables are read first on every system, so setting them moves the files
//! anywhere. Without a home folder, the temporary folder is used.

use std::path::PathBuf;

/// The user's home folder.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Folder of the files to keep: settings, car profiles, pins.
pub fn config() -> PathBuf {
    env_dir("APPDATA")
        .or_else(|| {
            if cfg!(target_os = "macos") {
                home().map(|h| h.join("Library").join("Application Support"))
            } else if cfg!(windows) {
                None
            } else {
                env_dir("XDG_CONFIG_HOME").or_else(|| home().map(|h| h.join(".config")))
            }
        })
        .unwrap_or_else(std::env::temp_dir)
}

/// Folder of the files that can be rebuilt or lost: decoded layers, Claude Code's work folder.
pub fn cache() -> PathBuf {
    env_dir("LOCALAPPDATA")
        .or_else(|| {
            if cfg!(target_os = "macos") {
                home().map(|h| h.join("Library").join("Caches"))
            } else if cfg!(windows) {
                None
            } else {
                env_dir("XDG_CACHE_HOME").or_else(|| home().map(|h| h.join(".cache")))
            }
        })
        .unwrap_or_else(std::env::temp_dir)
}

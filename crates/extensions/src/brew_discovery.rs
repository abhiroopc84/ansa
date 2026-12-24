//! Host discovery of the local `brew` executable for the run capability.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

fn executable_name() -> &'static str {
    if cfg!(windows) { "brew.exe" } else { "brew" }
}

fn find_on_path(path_env: Option<&OsStr>) -> Option<PathBuf> {
    let path_env = path_env?;
    let name = executable_name();
    std::env::split_paths(path_env)
        .filter(|directory| !directory.as_os_str().is_empty())
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

/// Locates Homebrew on `PATH` or in standard macOS/Linux install locations.
pub fn discover_brew() -> Option<PathBuf> {
    if let Some(found) = find_on_path(std::env::var_os("PATH").as_deref()) {
        return Some(found);
    }
    if cfg!(windows) {
        return None;
    }
    let _ = Path::new("");
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/brew"),
        PathBuf::from("/usr/local/bin/brew"),
        PathBuf::from("/home/linuxbrew/.linuxbrew/bin/brew"),
        PathBuf::from("/opt/local/bin/brew"),
    ];
    if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        candidates.push(PathBuf::from(home).join(".linuxbrew/bin/brew"));
    }
    candidates.into_iter().find(|candidate| candidate.is_file())
}

//! Minimal filesystem abstraction for sysfs/state/config testability.
use std::fs;
use std::path::Path;
pub trait Backend {
    fn read(&mut self, path: &str) -> Result<String, String>;
    fn write(&mut self, path: &str, value: &str) -> Result<(), String>;
    fn exists(&self, path: &str) -> bool;
    fn list(&mut self, dir: &str) -> Vec<String>;
    fn remove(&mut self, path: &str) -> Result<(), String>;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub config: String,
    pub state: String,
    pub tier_file: String,
    pub mode_file: String,
    pub turbo_file: String,
    pub manual_fan_file: String,
}
impl Default for Paths {
    fn default() -> Self {
        Self {
            config: "/etc/sv/config.toml".to_string(),
            state: "/run/sv/state.json".to_string(),
            tier_file: "/var/lib/sv/tier".to_string(),
            mode_file: "/var/lib/sv/mode".to_string(),
            turbo_file: "/var/lib/sv/turbo".to_string(),
            manual_fan_file: "/run/sv-sentinel/manual-fan".to_string(),
        }
    }
}
impl Paths {
    pub fn new(config: impl Into<String>, state: impl Into<String>) -> Self {
        Self {
            config: config.into(),
            state: state.into(),
            tier_file: "/var/lib/sv/tier".to_string(),
            mode_file: "/var/lib/sv/mode".to_string(),
            turbo_file: "/var/lib/sv/turbo".to_string(),
            manual_fan_file: "/run/sv-sentinel/manual-fan".to_string(),
        }
    }
}
#[derive(Debug, Default, Clone, Copy)]
pub struct FsBackend;
impl FsBackend {
    pub fn new() -> Self {
        Self
    }
}
impl Backend for FsBackend {
    fn read(&mut self, path: &str) -> Result<String, String> {
        fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
    }
    fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
        fs::write(path, value).map_err(|e| format!("{path}: {e}"))
    }
    fn exists(&self, path: &str) -> bool {
        Path::new(path).exists()
    }
    fn list(&mut self, dir: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
    fn remove(&mut self, path: &str) -> Result<(), String> {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{path}: {e}")),
        }
    }
}

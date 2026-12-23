//! Minimal filesystem abstraction for sysfs/state/config testability.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
pub trait Backend {
    fn read(&mut self, path: &str) -> Result<String, String>;
    fn write(&mut self, path: &str, value: &str) -> Result<(), String>;
    // Atomic same-directory write for intent/marker files (never sysfs/proc).
    fn write_atomic(&mut self, path: &str, value: &str) -> Result<(), String> {
        self.write(path, value)
    }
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
    fn write_atomic(&mut self, path: &str, value: &str) -> Result<(), String> {
        let target = Path::new(path);
        let name = target
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("{path}: no file name"))?;
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let tmp = parent.join(format!(".{name}.tmp.{}", std::process::id()));
        let result = (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp)?;
            file.set_permissions(fs::Permissions::from_mode(0o664))?;
            file.write_all(value.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, target)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(&tmp);
            return Err(format!("{path}: {e}"));
        }
        Ok(())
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

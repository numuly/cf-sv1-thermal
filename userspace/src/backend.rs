//! Minimal filesystem abstraction for sysfs/state/config testability.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn atomic_write_file_inner(
    path: &Path,
    value: &[u8],
    mode: u32,
    sync: bool,
    replace: bool,
) -> Result<(), String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("{}: no file name", path.display()))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let pid = std::process::id();
    let mut last_exists = false;
    for _ in 0..16 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let counter = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(".{name}.tmp.{pid}.{nanos}.{counter}"));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                last_exists = true;
                continue;
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let result = (|| -> std::io::Result<()> {
            file.set_permissions(fs::Permissions::from_mode(mode))?;
            file.write_all(value)?;
            if sync {
                file.sync_all()?;
            }
            Ok(())
        })();
        drop(file);
        let result = result.and_then(|()| {
            if replace {
                fs::rename(&tmp, path)
            } else {
                fs::hard_link(&tmp, path)?;
                // Publish already succeeded; temp cleanup failure must not report failure.
                let _ = fs::remove_file(&tmp);
                Ok(())
            }
        });
        if let Err(e) = result {
            let _ = fs::remove_file(&tmp);
            return Err(format!("{}: {e}", path.display()));
        }
        return Ok(());
    }
    Err(format!(
        "{}: could not create unique temp file{}",
        path.display(),
        if last_exists {
            " (name collisions)"
        } else {
            ""
        }
    ))
}

/// Atomic same-directory write: O_EXCL unpredictable temp + sync + rename.
/// Never follows a pre-placed temp symlink; retries on rare name collisions.
pub fn atomic_write_file(path: &Path, value: &[u8], mode: u32) -> Result<(), String> {
    atomic_write_file_inner(path, value, mode, true, true)
}

/// Atomic same-directory write that refuses to replace an existing target.
/// shortcut: publishes via hard_link, so vfat/exFAT targets fail; switch to
/// renameat2(RENAME_NOREPLACE) if such targets must be supported.
pub fn atomic_write_file_new(path: &Path, value: &[u8], mode: u32) -> Result<(), String> {
    atomic_write_file_inner(path, value, mode, true, false)
}

/// Atomic same-directory write for tmpfs/runtime snapshots: no fsync.
pub fn atomic_write_file_no_sync(path: &Path, value: &[u8], mode: u32) -> Result<(), String> {
    atomic_write_file_inner(path, value, mode, false, true)
}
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
        atomic_write_file(Path::new(path), value.as_bytes(), 0o664)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sv-next-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_write_file_does_not_follow_preplaced_symlink_and_sets_mode() {
        let dir = temp_dir("atomic-symlink");
        let victim = dir.join("victim");
        let target = dir.join("config.toml");
        fs::write(&victim, b"keep").unwrap();
        fs::write(&target, b"old").unwrap();
        // Old predictable temp name must not be followed even if planted.
        let stale = dir.join(format!(".config.toml.tmp.{}", std::process::id()));
        symlink(&victim, &stale).unwrap();

        atomic_write_file(&target, b"new-content", 0o644).unwrap();

        assert_eq!(fs::read(&victim).unwrap(), b"keep");
        assert_eq!(fs::read(&target).unwrap(), b"new-content");
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644);
        // stale symlink left alone (we didn't create/collide with it)
        assert!(
            fs::symlink_metadata(&stale)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&victim).unwrap(), b"keep");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn atomic_write_file_replaces_existing_regular_file() {
        let dir = temp_dir("atomic-replace");
        let target = dir.join("state.json");
        fs::write(&target, b"old\n").unwrap();
        atomic_write_file(&target, b"{\"ok\":true}\n", 0o644).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "{\"ok\":true}\n");
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn atomic_write_file_new_refuses_existing_target_and_sets_mode() {
        let dir = temp_dir("atomic-new");
        let target = dir.join("config.toml");
        fs::write(&target, b"old\n").unwrap();
        assert!(atomic_write_file_new(&target, b"new\n", 0o644).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old\n");
        let fresh = dir.join("fresh.toml");
        atomic_write_file_new(&fresh, b"fresh\n", 0o640).unwrap();
        assert_eq!(fs::read(&fresh).unwrap(), b"fresh\n");
        let mode = fs::metadata(&fresh).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn atomic_write_file_nosync_keeps_atomic_replace_and_mode() {
        let dir = temp_dir("atomic-nosync");
        let target = dir.join("state.json");
        fs::write(&target, b"old\n").unwrap();
        atomic_write_file_no_sync(&target, b"{\"ok\":true}\n", 0o644).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "{\"ok\":true}\n");
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644);
        let _ = fs::remove_dir_all(dir);
    }
}

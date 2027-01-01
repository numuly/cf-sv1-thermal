//! Minimal filesystem abstraction for sysfs/state/config testability.
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Intent files (`tier`/`mode`/`turbo`) must be tiny; anything larger is rejected.
pub const MAX_INTENT_BYTES: usize = 64;
/// Group-writable `sv-ctl` intent/marker mode for `/var/lib/sv/{tier,turbo}` and
/// `/run/sv-sentinel/manual-fan`.
pub const INTENT_FILE_MODE: u32 = 0o664;
/// Root-only canonical mode intent `/etc/sv/mode` (0644 root:root; not group/other writable).
pub const ROOT_ONLY_MODE_FILE_MODE: u32 = 0o644;
/// Manual-fan marker (`boottime=`/`boot_id=`/`speed=`) fits easily in 256 bytes.
pub const MAX_MARKER_BYTES: usize = 256;
/// Upper bound for sanitized error/reason strings (ASCII chars, so also bytes).
pub const MAX_ERROR_CHARS: usize = 160;
// Linux asm-generic / x86_64 fcntl.h values (std-only; no crate constants).
const O_NOFOLLOW: i32 = 0o400000;
const O_NONBLOCK: i32 = 0o4000;
const ELOOP: i32 = 40;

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
/// Result of a bounded, non-following read for intent/marker files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundedRead {
    Missing,
    Value(String),
    Invalid(String),
}

/// Sanitize a reason/error string to printable ASCII and `MAX_ERROR_CHARS` chars.
/// Never used to carry raw file contents.
pub fn bounded_reason(raw: &str) -> String {
    raw.chars()
        .take(MAX_ERROR_CHARS)
        .map(|c| if (' '..='~').contains(&c) { c } else { '?' })
        .collect()
}

/// Bounded printable preview for invalid values (max 24 chars, ASCII only).
pub fn safe_value_preview(raw: &str) -> String {
    let mut out = String::new();
    for (idx, ch) in raw.chars().enumerate() {
        if idx >= 24 {
            out.push_str("...");
            break;
        }
        if (' '..='~').contains(&ch) && ch != '"' && ch != '\\' {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    out
}

/// Bounded error text describing a bad intent value without echoing raw payloads.
pub fn invalid_value_message(prefix: &str, raw: &str) -> String {
    let preview = safe_value_preview(raw);
    bounded_reason(&format!(
        "{prefix}: invalid value (len={}, preview=\"{preview}\")",
        raw.len()
    ))
}

fn bounded_path(path: &Path) -> String {
    path.display().to_string()
}

fn bounded_invalid(path: &Path, reason: &str) -> BoundedRead {
    BoundedRead::Invalid(bounded_reason(&format!("{}: {reason}", bounded_path(path))))
}

/// Read at most `max_bytes` from a regular file opened read-only with
/// `O_NOFOLLOW | O_NONBLOCK`, then verify the opened descriptor via fstat.
/// Symlinks, directories, FIFOs, devices, oversized files and non-UTF-8 input
/// are rejected without blocking or retaining file content in the error.
pub fn read_bounded_regular(path: &Path, max_bytes: usize) -> BoundedRead {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return BoundedRead::Missing,
        Err(e) => {
            let reason = if e.raw_os_error() == Some(ELOOP) {
                "symlink rejected".to_string()
            } else {
                format!(
                    "open failed ({:?}, os error {})",
                    e.kind(),
                    e.raw_os_error().unwrap_or(-1)
                )
            };
            return bounded_invalid(path, &reason);
        }
    };
    let meta = match file.metadata() {
        Ok(meta) => meta,
        Err(e) => {
            return bounded_invalid(
                path,
                &format!(
                    "fstat failed ({:?}, os error {})",
                    e.kind(),
                    e.raw_os_error().unwrap_or(-1)
                ),
            );
        }
    };
    if !meta.file_type().is_file() {
        let kind = if meta.is_dir() {
            "directory"
        } else {
            "special file"
        };
        return bounded_invalid(path, &format!("not a regular file ({kind})"));
    }
    let limit = (max_bytes as u64).saturating_add(1);
    let mut buf = Vec::new();
    if let Err(e) = file.take(limit).read_to_end(&mut buf) {
        return bounded_invalid(
            path,
            &format!(
                "read failed ({:?}, os error {})",
                e.kind(),
                e.raw_os_error().unwrap_or(-1)
            ),
        );
    }
    if buf.len() > max_bytes {
        return bounded_invalid(path, &format!("too large (> {max_bytes} bytes)"));
    }
    match String::from_utf8(buf) {
        Ok(text) => BoundedRead::Value(text),
        Err(_) => bounded_invalid(path, "not valid UTF-8"),
    }
}

pub trait Backend {
    fn read(&mut self, path: &str) -> Result<String, String>;
    fn write(&mut self, path: &str, value: &str) -> Result<(), String>;
    // Atomic same-directory write for intent/marker files (never sysfs/proc).
    fn write_atomic(&mut self, path: &str, value: &str) -> Result<(), String> {
        self.write(path, value)
    }
    // Atomic same-directory write with an explicit file mode. Backends that
    // only model writes in memory can keep the default fallback.
    fn write_atomic_with_mode(
        &mut self,
        path: &str,
        value: &str,
        _mode: u32,
    ) -> Result<(), String> {
        self.write_atomic(path, value)
    }
    fn exists(&self, path: &str) -> bool;
    // Bounded safe read for intent/marker files. Mock/in-memory backends get an
    // equivalent in-memory bound; FsBackend overrides with a real fd-based read.
    fn read_bounded(&mut self, path: &str, max_bytes: usize) -> BoundedRead {
        if !self.exists(path) {
            return BoundedRead::Missing;
        }
        match self.read(path) {
            Ok(text) => {
                if text.len() > max_bytes {
                    BoundedRead::Invalid(bounded_reason(&format!(
                        "{path}: too large (> {max_bytes} bytes)"
                    )))
                } else {
                    BoundedRead::Value(text)
                }
            }
            Err(e) => BoundedRead::Invalid(bounded_reason(&format!("{path}: {e}"))),
        }
    }
    // Existence check that must not follow a final symlink.
    fn exists_no_follow(&self, path: &str) -> bool {
        self.exists(path)
    }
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
            mode_file: "/etc/sv/mode".to_string(),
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
            mode_file: "/etc/sv/mode".to_string(),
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
    fn read_bounded(&mut self, path: &str, max_bytes: usize) -> BoundedRead {
        read_bounded_regular(Path::new(path), max_bytes)
    }
    fn exists_no_follow(&self, path: &str) -> bool {
        fs::symlink_metadata(path).is_ok()
    }
    fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
        fs::write(path, value).map_err(|e| format!("{path}: {e}"))
    }
    fn write_atomic(&mut self, path: &str, value: &str) -> Result<(), String> {
        self.write_atomic_with_mode(path, value, INTENT_FILE_MODE)
    }
    fn write_atomic_with_mode(&mut self, path: &str, value: &str, mode: u32) -> Result<(), String> {
        atomic_write_file(Path::new(path), value.as_bytes(), mode)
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

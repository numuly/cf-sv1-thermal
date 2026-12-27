//! State snapshot writer/reader (`schema_version=1` JSON, atomic 0644).
use crate::json::Json;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
pub type StateSnapshot = Json;
pub const STATE_SCHEMA_VERSION: i64 = 1;
pub fn write_state_atomic(path: impl AsRef<Path>, state: &StateSnapshot) -> Result<(), String> {
    let path = path.as_ref();
    let mut text = state.to_string();
    text.push('\n');
    // /run is tmpfs: skip fsync but keep atomic tmp+rename/O_EXCL/0644.
    crate::backend::atomic_write_file_no_sync(path, text.as_bytes(), 0o644)
        .map_err(|e| format!("write state {e}"))
}
pub fn read_state(path: impl AsRef<Path>) -> Result<Option<StateSnapshot>, String> {
    let path = path.as_ref();
    match fs::read_to_string(path) {
        Ok(text) => Json::parse(&text)
            .map(Some)
            .map_err(|e| format!("state {}: {e}", path.display())),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("read state {}: {err}", path.display())),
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
    fn write_state_atomic_does_not_follow_old_tmp_symlink_and_sets_0644() {
        let dir = temp_dir("state-symlink");
        let victim = dir.join("victim");
        let target = dir.join("state.json");
        fs::write(&victim, b"keep").unwrap();
        fs::write(&target, b"old").unwrap();
        let stale = dir.join(format!(".state.json.tmp.{}", std::process::id()));
        symlink(&victim, &stale).unwrap();

        let state = Json::parse(r#"{"schema_version":1,"ok":true}"#).unwrap();
        write_state_atomic(&target, &state).unwrap();

        assert_eq!(fs::read(&victim).unwrap(), b"keep");
        let written = fs::read_to_string(&target).unwrap();
        assert!(written.contains("\"schema_version\":1"));
        assert!(written.ends_with('\n'));
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644);
        assert!(
            fs::symlink_metadata(&stale)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let _ = fs::remove_dir_all(dir);
    }
}

//! State snapshot writer/reader (`schema_version=1` JSON, atomic 0644).
use crate::json::Json;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
pub type StateSnapshot = Json;
pub const STATE_SCHEMA_VERSION: i64 = 1;
pub fn write_state_atomic(path: impl AsRef<Path>, state: &StateSnapshot) -> Result<(), String> {
    let path = path.as_ref();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "state path has no file name".to_string())?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let tmp = parent.join(format!(".{name}.tmp.{}", std::process::id()));
    let mut text = state.to_string();
    text.push('\n');
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        file.set_permissions(fs::Permissions::from_mode(0o644))?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if let Err(err) = result {
        let _ = fs::remove_file(&tmp);
        return Err(format!("write state {}: {err}", path.display()));
    }
    Ok(())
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

//! Pure `/etc/sv.conf` INI -> `/etc/sv/config.toml` migration plan and file apply.
use crate::config::Config;
use crate::model::{FanMode, FanTuning, PlMode};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ini {
    sections: BTreeMap<String, BTreeMap<String, String>>,
}
impl Ini {
    pub fn parse(text: &str) -> Self {
        let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut current = String::new();
        sections.entry(current.clone()).or_default();
        for raw in text.lines() {
            let line = strip_inline_comment(raw).trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[')
                && let Some(name) = rest.strip_suffix(']')
            {
                current = name.trim().to_ascii_lowercase();
                sections.entry(current.clone()).or_default();
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                sections
                    .entry(current.clone())
                    .or_default()
                    .insert(key.trim().to_ascii_lowercase(), value.trim().to_owned());
            }
        }
        Self { sections }
    }
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .get(section)
            .and_then(|m| m.get(key))
            .map(String::as_str)
    }
    pub fn sections(&self) -> impl Iterator<Item = (&str, &BTreeMap<String, String>)> {
        self.sections.iter().map(|(s, m)| (s.as_str(), m))
    }
}
fn strip_inline_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut prev_ws = true;
    for (i, &b) in bytes.iter().enumerate() {
        if (b == b'#' || b == b';') && prev_ws {
            return &line[..i];
        }
        prev_ws = b == b' ' || b == b'\t';
    }
    line
}
#[derive(Clone, Debug, PartialEq)]
pub struct MigrationPlan {
    pub config: Config,
    pub toml: String,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub backup_path: PathBuf,
}
#[derive(Clone, Debug, PartialEq)]
pub struct MigrationOutcome {
    pub applied: bool,
    pub dry_run: bool,
    pub noop: bool,
    pub backup_written: bool,
    pub new_written: bool,
    pub plan: Option<MigrationPlan>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MigrationError {
    Plan(Vec<String>),
    TargetExists(PathBuf),
    BackupConflict(PathBuf),
    Io(String),
}
impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MigrationError::Plan(e) => write!(f, "migration plan failed: {}", e.join("; ")),
            MigrationError::TargetExists(p) => {
                write!(f, "refusing to overwrite existing target {}", p.display())
            }
            MigrationError::BackupConflict(p) => write!(
                f,
                "refusing to overwrite existing backup with different content: {}",
                p.display()
            ),
            MigrationError::Io(e) => write!(f, "migration I/O: {e}"),
        }
    }
}
impl std::error::Error for MigrationError {}
pub fn backup_path_for(old_path: &Path) -> PathBuf {
    let mut os = old_path.as_os_str().to_os_string();
    os.push(".bak");
    PathBuf::from(os)
}
const FAN_TUNING_KEYS: &[&str] = &[
    "fan_duty_min",
    "fan_duty_max",
    "fan_target_c",
    "fan_target_c_balanced",
    "fan_target_c_performance",
    "fan_target_idle_c",
    "fan_idle_power_w",
    "fan_load_power_w",
    "fan_idle_dwell_s",
    "fan_load_dwell_s",
    "fan_load_kick_pct",
    "fan_deadband_c",
    "fan_kp_pct_c",
    "fan_ki_centi_pct_c",
    "fan_release_bleed_centi_pct",
    "fan_rate_pct",
    "fan_die_target_c",
    "fan_die_scale",
];
fn parse_bool(raw: &str) -> Result<bool, String> {
    match raw.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("expected true/false, got {other:?}")),
    }
}
fn parse_u64(raw: &str) -> Result<u64, String> {
    raw.trim()
        .parse::<u64>()
        .map_err(|_| format!("expected non-negative integer, got {:?}", raw.trim()))
}
fn parse_i64(raw: &str) -> Result<i64, String> {
    raw.trim()
        .parse::<i64>()
        .map_err(|_| format!("expected integer, got {:?}", raw.trim()))
}
fn is_retired(key: &str) -> bool {
    matches!(key, "high" | "reset_band" | "quiet_hold" | "skin_band_c")
        || key.starts_with("ambient_")
}
fn apply_fan_tuning(t: &mut FanTuning, key: &str, raw: &str) -> Result<(), String> {
    let short = key.strip_prefix("fan_").unwrap_or(key);
    let as_i32 = |r: &str| -> Result<i32, String> {
        i32::try_from(parse_i64(r)?).map_err(|_| "integer out of range".into())
    };
    let as_u8 = |r: &str| -> Result<u8, String> {
        u8::try_from(parse_i64(r)?).map_err(|_| "integer out of range".into())
    };
    match short {
        "duty_min" => {
            let n = as_u8(raw)?;
            if n > 100 {
                return Err("duty_min out of range 0..=100".into());
            }
            t.duty_min = n;
        }
        "duty_max" => {
            let n = as_u8(raw)?;
            if n > 100 {
                return Err("duty_max out of range 0..=100".into());
            }
            t.duty_max = n;
        }
        "target_c"
        | "target_c_balanced"
        | "target_c_performance"
        | "target_idle_c"
        | "die_target_c" => {
            let n = as_i32(raw)?;
            if !(0..=120).contains(&n) {
                return Err(format!("{short} out of range 0..=120"));
            }
            match short {
                "target_c" => t.target_c = n,
                "target_c_balanced" => t.target_c_balanced = n,
                "target_c_performance" => t.target_c_performance = n,
                "target_idle_c" => t.target_idle_c = n,
                _ => t.die_target_c = n,
            }
        }
        "idle_power_w" => {
            let v = raw
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("expected number, got {:?}", raw.trim()))?;
            if !v.is_finite() || v < 0.0 || v > 500.0 {
                return Err("idle_power_w out of range 0..=500".into());
            }
            t.idle_power_w = v;
        }
        "load_power_w" => {
            let v = raw
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("expected number, got {:?}", raw.trim()))?;
            if !v.is_finite() || v < 0.0 || v > 500.0 {
                return Err("load_power_w out of range 0..=500".into());
            }
            t.load_power_w = v;
        }
        "idle_dwell_s" => t.idle_dwell_s = parse_u64(raw)?,
        "load_dwell_s" => t.load_dwell_s = parse_u64(raw)?,
        "load_kick_pct" => {
            let n = as_u8(raw)?;
            if n > 100 {
                return Err("load_kick_pct out of range 0..=100".into());
            }
            t.load_kick_pct = n;
        }
        "deadband_c" => {
            let n = as_i32(raw)?;
            if !(0..=40).contains(&n) {
                return Err("deadband_c out of range 0..=40".into());
            }
            t.deadband_c = n;
        }
        "kp_pct_c" => {
            let n = as_i32(raw)?;
            if !(0..=100).contains(&n) {
                return Err("kp_pct_c out of range 0..=100".into());
            }
            t.kp_pct_c = n;
        }
        "ki_centi_pct_c" => {
            let n = as_i32(raw)?;
            if !(0..=10_000).contains(&n) {
                return Err("ki_centi_pct_c out of range 0..=10000".into());
            }
            t.ki_centi_pct_c = n;
        }
        "release_bleed_centi_pct" => {
            let n =
                u16::try_from(parse_i64(raw)?).map_err(|_| "integer out of range".to_string())?;
            if n > 10_000 {
                return Err("release_bleed_centi_pct out of range 0..=10000".into());
            }
            t.release_bleed_centi_pct = n;
        }
        "rate_pct" => {
            let n = as_u8(raw)?;
            if !(1..=100).contains(&n) {
                return Err("rate_pct out of range 1..=100".into());
            }
            t.rate_pct = n;
        }
        "die_scale" => {
            let n = as_i32(raw)?;
            if !(1..=100).contains(&n) {
                return Err("die_scale out of range 1..=100".into());
            }
            t.die_scale = n;
        }
        _ => return Err(format!("unknown fan tuning key {key}")),
    }
    Ok(())
}
pub fn plan_migration(old_text: &str, old_path: &Path) -> MigrationPlan {
    let ini = Ini::parse(old_text);
    let mut cfg = Config::default();
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let gov = ini.sections().find(|(name, _)| *name == "governor");
    let gov_map: BTreeMap<String, String> = gov.map(|(_, m)| m.clone()).unwrap_or_default();
    let fan_cont = match gov_map.get("fan_continuous") {
        Some(v) => match parse_bool(v) {
            Ok(b) => Some(b),
            Err(e) => {
                errors.push(format!("[governor] fan_continuous: {e}"));
                None
            }
        },
        None => None,
    };
    let pl_per_tier = match gov_map.get("pl_per_tier") {
        Some(v) => match parse_bool(v) {
            Ok(b) => Some(b),
            Err(e) => {
                errors.push(format!("[governor] pl_per_tier: {e}"));
                None
            }
        },
        None => None,
    };
    let mut pl_watts: Option<Option<u8>> = None;
    if let Some(raw) = gov_map.get("pl_watts") {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            warnings.push("[governor] pl_watts is empty; PL control stays default".into());
            pl_watts = Some(None);
        } else {
            match parse_i64(trimmed) {
                Ok(w) => match u8::try_from(w) {
                    Ok(n) if (3..=20).contains(&n) => pl_watts = Some(Some(n)),
                    _ => errors.push(format!(
                        "[governor] pl_watts={raw:?} invalid (expected integer 3..=20)"
                    )),
                },
                Err(_) => errors.push(format!(
                    "[governor] pl_watts={raw:?} invalid (expected integer 3..=20)"
                )),
            }
        }
    }
    if pl_per_tier == Some(true) && pl_watts.is_some_and(|w| w.is_some()) {
        errors.push(
            "[governor] pl_per_tier and pl_watts are mutually exclusive; refusing migration".into(),
        );
    } else if pl_per_tier == Some(true) {
        cfg.pl = PlMode::Auto;
        if fan_cont.is_none() {
            // no-op: absence already default
        }
    } else if let Some(Some(w)) = pl_watts {
        cfg.pl = PlMode::Manual(w);
    }
    if pl_per_tier == Some(false) {
        if pl_watts.is_some_and(|w| w.is_some()) {
            warnings.push(
                "[governor] pl_per_tier=false (tier envelope off) has no new equivalent; fixed pl_watts kept as manual PL"
                    .into(),
            );
        } else {
            warnings.push(
                "[governor] pl_per_tier=false (PL control off) has no new equivalent; keeping default auto"
                    .into(),
            );
        }
    }
    // PI fan mode and tuning.
    match fan_cont {
        Some(true) => cfg.fan = FanMode::Pi,
        Some(false) => cfg.fan = FanMode::Auto,
        None => {}
    }
    let tuning_present: Vec<(&String, &String)> = gov_map
        .iter()
        .filter(|(k, _)| FAN_TUNING_KEYS.contains(&k.as_str()))
        .collect();
    if !tuning_present.is_empty() {
        if fan_cont == Some(true) {
            for (k, v) in &tuning_present {
                if let Err(e) = apply_fan_tuning(&mut cfg.fan_tuning, k, v) {
                    errors.push(format!("[governor] {k}: {e}"));
                }
            }
        } else {
            for (k, _) in &tuning_present {
                warnings.push(format!(
                    "[governor] {k} not migrated because fan_continuous is not true"
                ));
            }
        }
    }
    // PL vendor keys.
    let mut vendor_explicit = None;
    if let Some(raw) = gov_map.get("vendor_perf") {
        match parse_bool(raw) {
            Ok(v) => {
                cfg.vendor_perf = v;
                vendor_explicit = Some(v);
            }
            Err(e) => errors.push(format!("[governor] vendor_perf: {e}")),
        }
    }
    if vendor_explicit == Some(true)
        && (pl_per_tier != Some(true) || pl_watts.is_some_and(|w| w.is_some()))
    {
        errors.push(
            "[governor] vendor_perf=true requires pl_per_tier=true and no pl_watts; \
             incompatible combination"
                .into(),
        );
    }
    // Manual PL cannot carry vendor_perf=true; explicit true above still errors.
    if cfg.pl != PlMode::Auto && vendor_explicit != Some(true) {
        cfg.vendor_perf = false;
    }
    if let Some(raw) = gov_map.get("vendor_min_busy_pct") {
        match parse_i64(raw) {
            Ok(v) => match u8::try_from(v) {
                Ok(n) if (0..=100).contains(&n) => cfg.vendor_min_busy_pct = n,
                _ => errors.push(format!(
                    "[governor] vendor_min_busy_pct={raw:?} out of range 0..=100"
                )),
            },
            Err(_) => errors.push(format!(
                "[governor] vendor_min_busy_pct={raw:?} out of range 0..=100"
            )),
        }
    }
    if let Some(raw) = gov_map.get("vendor_vr_fallback_c") {
        match parse_i64(raw) {
            Ok(v) => match i32::try_from(v) {
                Ok(n) if (1..=100).contains(&n) => cfg.vendor_vr_fallback_c = n,
                _ => errors.push(format!(
                    "[governor] vendor_vr_fallback_c={raw:?} out of range 1..=100"
                )),
            },
            Err(_) => errors.push(format!(
                "[governor] vendor_vr_fallback_c={raw:?} out of range 1..=100"
            )),
        }
    }
    if let Some(raw) = gov_map.get("skin_trust") {
        match parse_bool(raw) {
            Ok(v) => cfg.skin_trust = v,
            Err(e) => errors.push(format!("[governor] skin_trust: {e}")),
        }
    }
    // Timers and curve tunables.
    for (key, apply) in [
        ("low", 0u8),
        ("gap_reset", 1),
        ("reassert_cool", 2),
        ("reassert_quiet", 3),
        ("pl_reassert", 4),
        ("pl_step_interval", 5),
        ("skin_gate_hyst_c", 6),
        ("die_reflex_c", 7),
    ] {
        if let Some(raw) = gov_map.get(key) {
            match parse_i64(raw) {
                Ok(v) => match apply {
                    0 => match i32::try_from(v) {
                        Ok(n) if (1..=60).contains(&n) => cfg.low = n,
                        _ => errors.push(format!("[governor] {key}={raw:?} out of range")),
                    },
                    1..=5 => match u64::try_from(v) {
                        Ok(n) if n > 0 => match apply {
                            1 => cfg.gap_reset = n,
                            2 => cfg.reassert_cool = n,
                            3 => cfg.reassert_quiet = n,
                            4 => cfg.pl_reassert = n,
                            _ => cfg.pl_step_interval = n,
                        },
                        _ => errors.push(format!("[governor] {key}={raw:?} out of range")),
                    },
                    6 => match i32::try_from(v) {
                        Ok(n) if (0..=40).contains(&n) => cfg.skin_gate_hyst_c = n,
                        _ => errors.push(format!("[governor] {key}={raw:?} out of range")),
                    },
                    _ => match i32::try_from(v) {
                        Ok(n) if (1..=100).contains(&n) => cfg.die_reflex_c = n,
                        _ => errors.push(format!("[governor] {key}={raw:?} out of range")),
                    },
                },
                Err(_) => errors.push(format!("[governor] {key}={raw:?} is not an integer")),
            }
        }
    }
    if let Some(raw) = gov_map.get("bootstrap_at") {
        let t = raw.trim();
        if t.is_empty() {
            cfg.bootstrap_at = Vec::new();
        } else {
            let mut pts = Vec::new();
            let mut bad = false;
            for part in t.split(',') {
                match part.trim().parse::<u64>() {
                    Ok(p) if p > 0 && p <= 3600 => {
                        if pts.last().is_some_and(|last| *last >= p) {
                            bad = true;
                            break;
                        }
                        pts.push(p);
                    }
                    _ => {
                        bad = true;
                        break;
                    }
                }
            }
            if bad {
                errors.push(format!(
                    "[governor] bootstrap_at={raw:?} is not an ascending list of seconds"
                ));
            } else {
                cfg.bootstrap_at = pts;
            }
        }
    }
    if let Some(raw) = gov_map.get("skin_gate_c") {
        let t = raw.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("off") {
            cfg.skin_gate_c = None;
        } else {
            match parse_i64(t) {
                Ok(v) => match i32::try_from(v) {
                    Ok(n) if (1..=60).contains(&n) => cfg.skin_gate_c = Some(n),
                    _ => errors.push(format!(
                        "[governor] skin_gate_c={raw:?} invalid (integer 1..=60 or off)"
                    )),
                },
                Err(_) => errors.push(format!(
                    "[governor] skin_gate_c={raw:?} invalid (integer 1..=60 or off)"
                )),
            }
        }
    }
    // Every key is accounted for: mapped, retired warning, or no-equivalent warning.
    for (section, map) in ini.sections() {
        for key in map.keys() {
            if is_retired(key) {
                warnings.push(format!(
                    "[{section}] {key} is retired and has no effect; not migrated"
                ));
                continue;
            }
            if section == "governor"
                && (matches!(
                    key.as_str(),
                    "fan_continuous"
                        | "pl_per_tier"
                        | "pl_watts"
                        | "vendor_perf"
                        | "vendor_min_busy_pct"
                        | "vendor_vr_fallback_c"
                        | "skin_trust"
                        | "low"
                        | "gap_reset"
                        | "reassert_cool"
                        | "reassert_quiet"
                        | "bootstrap_at"
                        | "pl_reassert"
                        | "pl_step_interval"
                        | "skin_gate_c"
                        | "skin_gate_hyst_c"
                        | "die_reflex_c"
                ) || FAN_TUNING_KEYS.contains(&key.as_str()))
            {
                continue;
            }
            warnings.push(format!(
                "[{section}] {key} has no equivalent in config.toml; not migrated"
            ));
        }
    }
    let toml = cfg.to_toml();
    if errors.is_empty() {
        match Config::parse(&toml) {
            Ok(parsed) if parsed == cfg => {}
            Ok(_) => errors.push("generated TOML round-trip mismatch".into()),
            Err(e) => errors.push(format!("generated TOML failed validation: {e}")),
        }
    }
    MigrationPlan {
        config: cfg,
        toml,
        warnings,
        errors,
        backup_path: backup_path_for(old_path),
    }
}
pub fn migrate(
    old_path: &Path,
    new_path: &Path,
    dry_run: bool,
) -> Result<MigrationOutcome, MigrationError> {
    let old_bytes = match fs::read(old_path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(MigrationOutcome {
                applied: false,
                dry_run,
                noop: true,
                backup_written: false,
                new_written: false,
                plan: None,
            });
        }
        Err(e) => {
            return Err(MigrationError::Io(format!(
                "read {}: {e}",
                old_path.display()
            )));
        }
    };
    let old_text = String::from_utf8(old_bytes.clone())
        .map_err(|e| MigrationError::Io(format!("old config is not UTF-8: {e}")))?;
    let plan = plan_migration(&old_text, old_path);
    if !plan.errors.is_empty() {
        return Err(MigrationError::Plan(plan.errors));
    }
    if new_path.exists() {
        return Err(MigrationError::TargetExists(new_path.to_path_buf()));
    }
    let backup = plan.backup_path.clone();
    if let Ok(meta) = std::fs::symlink_metadata(&backup) {
        if !meta.file_type().is_file() {
            return Err(MigrationError::BackupConflict(backup));
        }
        let existing = fs::read(&backup)
            .map_err(|e| MigrationError::Io(format!("read {}: {e}", backup.display())))?;
        if existing != old_bytes {
            return Err(MigrationError::BackupConflict(backup));
        }
    }
    if dry_run {
        return Ok(MigrationOutcome {
            applied: false,
            dry_run: true,
            noop: false,
            backup_written: false,
            new_written: false,
            plan: Some(plan),
        });
    }
    let mut backup_written = false;
    if std::fs::symlink_metadata(&backup).is_err() {
        let mode = fs::metadata(old_path)
            .map(|m| m.permissions().mode() & 0o777)
            .unwrap_or(0o644);
        match crate::backend::atomic_write_file_new(&backup, &old_bytes, mode) {
            Ok(()) => backup_written = true,
            Err(e) => match std::fs::symlink_metadata(&backup) {
                Ok(meta) if meta.file_type().is_file() => {
                    let existing = fs::read(&backup).map_err(|e| {
                        MigrationError::Io(format!("read {}: {e}", backup.display()))
                    })?;
                    if existing != old_bytes {
                        return Err(MigrationError::BackupConflict(backup));
                    }
                }
                Ok(_) => return Err(MigrationError::BackupConflict(backup)),
                Err(_) => {
                    return Err(MigrationError::Io(format!(
                        "write {}: {e}",
                        backup.display()
                    )));
                }
            },
        }
    }
    if let Err(e) =
        crate::backend::atomic_write_file_new(new_path, plan.config.to_toml().as_bytes(), 0o644)
    {
        if std::fs::symlink_metadata(new_path).is_ok() {
            return Err(MigrationError::TargetExists(new_path.to_path_buf()));
        }
        return Err(MigrationError::Io(format!(
            "write {}: {e}",
            new_path.display()
        )));
    }
    Ok(MigrationOutcome {
        applied: true,
        dry_run: false,
        noop: false,
        backup_written,
        new_written: true,
        plan: Some(plan),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};
    use std::thread;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sv-migrate-{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn migrate_noop_when_old_missing() {
        let dir = temp_dir("noop");
        let old = dir.join("sv.conf");
        let new = dir.join("config.toml");
        let out = migrate(&old, &new, false).unwrap();
        assert!(out.noop);
        assert!(!out.applied);
        assert!(!new.exists());
    }

    #[test]
    fn migrate_dry_run_does_not_write() {
        let dir = temp_dir("dry");
        let old = dir.join("sv.conf");
        let new = dir.join("config.toml");
        std::fs::write(&old, "").unwrap();
        let out = migrate(&old, &new, true).unwrap();
        assert!(out.dry_run);
        assert!(!out.applied);
        assert!(!new.exists());
        assert!(!backup_path_for(&old).exists());
    }

    #[test]
    fn migrate_writes_backup_and_new_config() {
        let dir = temp_dir("ok");
        let old = dir.join("sv.conf");
        let new = dir.join("config.toml");
        std::fs::write(&old, "[governor]\nvendor_min_busy_pct=42\n").unwrap();
        let out = migrate(&old, &new, false).unwrap();
        assert!(out.applied);
        assert!(out.backup_written);
        assert!(out.new_written);
        assert_eq!(
            std::fs::read(backup_path_for(&old)).unwrap(),
            b"[governor]\nvendor_min_busy_pct=42\n"
        );
        let written = std::fs::read_to_string(&new).unwrap();
        assert!(written.contains("vendor_min_busy_pct = 42"));
    }

    #[test]
    fn migrate_refuses_existing_target() {
        let dir = temp_dir("exists");
        let old = dir.join("sv.conf");
        let new = dir.join("config.toml");
        std::fs::write(&old, "").unwrap();
        std::fs::write(&new, "keep\n").unwrap();
        let err = migrate(&old, &new, false).unwrap_err();
        assert!(matches!(err, MigrationError::TargetExists(_)));
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "keep\n");
    }

    #[test]
    fn migrate_refuses_symlink_backup_path() {
        let dir = temp_dir("symlink-backup");
        let old = dir.join("sv.conf");
        let new = dir.join("config.toml");
        std::fs::write(&old, "[governor]\nvendor_min_busy_pct=42\n").unwrap();
        let backup = backup_path_for(&old);
        std::os::unix::fs::symlink(dir.join("decoy"), &backup).unwrap();
        let err = migrate(&old, &new, false).unwrap_err();
        assert!(matches!(err, MigrationError::BackupConflict(_)));
        assert!(!new.exists());
    }

    #[test]
    fn concurrent_migrate_does_not_overwrite_target() {
        let dir = temp_dir("concurrent");
        let old = dir.join("sv.conf");
        let new = dir.join("config.toml");
        std::fs::write(&old, "[governor]\nvendor_min_busy_pct=55\n").unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let barrier = barrier.clone();
            let old = old.clone();
            let new = new.clone();
            handles.push(thread::spawn(move || {
                barrier.wait();
                migrate(&old, &new, false)
            }));
        }
        let mut ok = 0;
        let mut refused = 0;
        for h in handles {
            match h.join().unwrap() {
                Ok(out) => {
                    assert!(out.applied);
                    ok += 1;
                }
                Err(MigrationError::TargetExists(_)) | Err(MigrationError::BackupConflict(_)) => {
                    refused += 1;
                }
                Err(e) => panic!("unexpected error: {e}"),
            }
        }
        assert_eq!(ok, 1);
        assert_eq!(refused, 1);
        let written = std::fs::read_to_string(&new).unwrap();
        assert!(written.contains("vendor_min_busy_pct = 55"));
        assert_eq!(
            std::fs::read(backup_path_for(&old)).unwrap(),
            b"[governor]\nvendor_min_busy_pct=55\n"
        );
    }
}

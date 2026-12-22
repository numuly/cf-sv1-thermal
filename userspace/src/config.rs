//! Strict, std-only TOML subset parser and atomic writer for `/etc/sv/config.toml`.
use std::collections::HashMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
pub use crate::model::Config;
use crate::model::{FanMode, PlMode, TierIntent, TurboMode, PL_MAX_W, PL_MIN_W};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);
impl ConfigError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}
impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ConfigError {}
fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if in_string {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '#' {
            return &line[..i];
        }
    }
    line
}
fn unquote(raw: &str) -> Result<&str, ConfigError> {
    let s = raw.trim();
    if s.len() < 2 || !s.starts_with('"') || !s.ends_with('"') {
        return Err(ConfigError::new(format!("expected quoted string, got {s}")));
    }
    let inner = &s[1..s.len() - 1];
    if inner.contains('"') || inner.contains('\\') || inner.chars().any(|c| c.is_control()) {
        return Err(ConfigError::new(format!("invalid string literal {s}")));
    }
    Ok(inner)
}
fn parse_int(raw: &str) -> Result<i64, ConfigError> {
    let s = raw.trim();
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ConfigError::new(format!("expected integer, got {s}")));
    }
    s.parse::<i64>()
        .map_err(|_| ConfigError::new(format!("integer out of range: {s}")))
}
fn parse_bool(raw: &str) -> Result<bool, ConfigError> {
    match raw.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(ConfigError::new(format!(
            "expected true or false, got {other}"
        ))),
    }
}
fn retired_key(key: &str) -> bool {
    matches!(key, "high" | "reset_band" | "quiet_hold" | "skin_band_c")
        || key.starts_with("ambient_")
}
fn check_keys(
    section: &str,
    map: &HashMap<String, (String, usize)>,
    allowed: &[&str],
) -> Result<(), ConfigError> {
    for (key, (_, line)) in map {
        if retired_key(key) {
            return Err(ConfigError::new(format!(
                "line {line}: retired key '{key}' is not allowed in [{section}]"
            )));
        }
        if !allowed.contains(&key.as_str()) {
            return Err(ConfigError::new(format!(
                "line {line}: unknown key '{key}' in [{section}]"
            )));
        }
    }
    Ok(())
}
fn get_quoted<'a>(
    map: &'a HashMap<String, (String, usize)>,
    key: &str,
    section: &str,
) -> Result<Option<&'a str>, ConfigError> {
    match map.get(key) {
        Some((raw, line)) => unquote(raw)
            .map(Some)
            .map_err(|e| ConfigError::new(format!("line {line}: [{section}].{key}: {e}"))),
        None => Ok(None),
    }
}
fn get_int(
    map: &HashMap<String, (String, usize)>,
    key: &str,
    section: &str,
) -> Result<Option<i64>, ConfigError> {
    match map.get(key) {
        Some((raw, line)) => parse_int(raw)
            .map(Some)
            .map_err(|e| ConfigError::new(format!("line {line}: [{section}].{key}: {e}"))),
        None => Ok(None),
    }
}
impl Config {
    /// Parse the strict TOML subset. Missing sections/keys use defaults; unknown,
    /// retired, stale, duplicate or out-of-range input fails closed.
    pub fn parse(input: &str) -> Result<Config, ConfigError> {
        let mut sections: HashMap<String, HashMap<String, (String, usize)>> = HashMap::new();
        let mut current: Option<String> = None;
        for (index, raw_line) in input.lines().enumerate() {
            let line_no = index + 1;
            let line = strip_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') {
                if !line.ends_with(']') || line.len() < 3 {
                    return Err(ConfigError::new(format!(
                        "line {line_no}: malformed section header"
                    )));
                }
                let name = line[1..line.len() - 1].trim();
                if !matches!(name, "sv" | "governor" | "fan" | "pl" | "turbo") {
                    return Err(ConfigError::new(format!(
                        "line {line_no}: unknown section [{name}]"
                    )));
                }
                if sections.contains_key(name) {
                    return Err(ConfigError::new(format!(
                        "line {line_no}: duplicate section [{name}]"
                    )));
                }
                sections.insert(name.to_string(), HashMap::new());
                current = Some(name.to_string());
                continue;
            }
            let (key, value) = line.split_once('=').ok_or_else(|| {
                ConfigError::new(format!("line {line_no}: expected key = value"))
            })?;
            let key = key.trim();
            let value = value.trim();
            if key.is_empty() || value.is_empty() {
                return Err(ConfigError::new(format!(
                    "line {line_no}: empty key or value"
                )));
            }
            let section = current.as_deref().ok_or_else(|| {
                ConfigError::new(format!("line {line_no}: key '{key}' outside a section"))
            })?;
            if retired_key(key) {
                return Err(ConfigError::new(format!(
                    "line {line_no}: retired key '{key}' is not allowed"
                )));
            }
            let map = sections.get_mut(section).ok_or_else(|| {
                ConfigError::new(format!("line {line_no}: unknown section [{section}]"))
            })?;
            if map.contains_key(key) {
                return Err(ConfigError::new(format!(
                    "line {line_no}: duplicate key '{key}' in [{section}]"
                )));
            }
            map.insert(key.to_string(), (value.to_string(), line_no));
        }
        let mut cfg = Config::default();
        if let Some(sv) = sections.get("sv") {
            check_keys("sv", sv, &["version", "firmware_handback"])?;
            if let Some(version) = get_int(sv, "version", "sv")? {
                if version != 1 {
                    return Err(ConfigError::new(format!(
                        "unsupported version {version} (must be 1)"
                    )));
                }
                cfg.version = 1;
            }
            if let Some((raw, line)) = sv.get("firmware_handback") {
                cfg.firmware_handback = parse_bool(raw).map_err(|e| {
                    ConfigError::new(format!("line {line}: [sv].firmware_handback: {e}"))
                })?;
            }
        }
        if let Some(gov) = sections.get("governor") {
            check_keys("governor", gov, &["tier"])?;
            if let Some(tier) = get_quoted(gov, "tier", "governor")? {
                cfg.tier = TierIntent::parse(tier).ok_or_else(|| {
                    ConfigError::new(format!("invalid tier '{tier}' (auto|power-saver|balanced|performance)"))
                })?;
            }
        }
        if let Some(fan) = sections.get("fan") {
            check_keys("fan", fan, &["mode", "percent"])?;
            let mode = get_quoted(fan, "mode", "fan")?.unwrap_or("auto");
            let percent = get_int(fan, "percent", "fan")?;
            cfg.fan = match mode {
                "auto" | "cool" | "quiet" if percent.is_some() => {
                    return Err(ConfigError::new(format!(
                        "stale percent is not allowed for fan mode '{mode}'"
                    )));
                }
                "auto" => FanMode::Auto,
                "cool" => FanMode::Cool,
                "quiet" => FanMode::Quiet,
                "percent" => {
                    let n = percent.ok_or_else(|| {
                        ConfigError::new("fan mode 'percent' requires percent in 1..=100")
                    })?;
                    if !(1..=100).contains(&n) {
                        return Err(ConfigError::new(format!(
                            "fan percent {n} out of range 1..=100"
                        )));
                    }
                    FanMode::Percent(n as u8)
                }
                other => {
                    return Err(ConfigError::new(format!(
                        "invalid fan mode '{other}' (auto|quiet|cool|percent)"
                    )));
                }
            };
        }
        if let Some(pl) = sections.get("pl") {
            check_keys("pl", pl, &["mode", "watts"])?;
            let mode = get_quoted(pl, "mode", "pl")?.unwrap_or("auto");
            let watts = get_int(pl, "watts", "pl")?;
            cfg.pl = match mode {
                "auto" if watts.is_some() => {
                    return Err(ConfigError::new(
                        "stale watts is not allowed for pl mode 'auto'",
                    ));
                }
                "auto" => PlMode::Auto,
                "manual" => {
                    let w = watts.ok_or_else(|| {
                        ConfigError::new("pl mode 'manual' requires watts in 3..=20")
                    })?;
                    if w < i64::from(PL_MIN_W) || w > i64::from(PL_MAX_W) {
                        return Err(ConfigError::new(format!(
                            "pl watts {w} out of range 3..=20"
                        )));
                    }
                    PlMode::Manual(w as u8)
                }
                other => {
                    return Err(ConfigError::new(format!(
                        "invalid pl mode '{other}' (auto|manual)"
                    )));
                }
            };
        }
        if let Some(turbo) = sections.get("turbo") {
            check_keys("turbo", turbo, &["mode"])?;
            if let Some(mode) = get_quoted(turbo, "mode", "turbo")? {
                cfg.turbo = TurboMode::parse(mode)
                    .ok_or_else(|| ConfigError::new(format!("invalid turbo mode '{mode}' (auto|on|off)")))?;
            }
        }
        Ok(cfg)
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Config, ConfigError> {
        let path = path.as_ref();
        let contents = fs::read_to_string(path)
            .map_err(|e| ConfigError::new(format!("read {}: {e}", path.display())))?;
        Config::parse(&contents)
    }
    pub fn parse_file(path: impl AsRef<Path>) -> Result<Config, ConfigError> {
        Config::load(path)
    }
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        out.push_str("[sv]\n");
        out.push_str(&format!("version = {}\n", self.version));
        out.push_str(&format!("firmware_handback = {}\n\n", self.firmware_handback));
        out.push_str("[governor]\n");
        out.push_str(&format!("tier = \"{}\"\n\n", self.tier.as_str()));
        out.push_str("[fan]\n");
        out.push_str(&format!("mode = \"{}\"\n", self.fan.mode_name()));
        if let FanMode::Percent(n) = self.fan {
            out.push_str(&format!("percent = {n}\n"));
        }
        out.push_str("\n[pl]\n");
        out.push_str(&format!("mode = \"{}\"\n", self.pl.mode_name()));
        if let PlMode::Manual(w) = self.pl {
            out.push_str(&format!("watts = {w}\n"));
        }
        out.push_str("\n[turbo]\n");
        out.push_str(&format!("mode = \"{}\"\n", self.turbo.as_str()));
        out
    }
    /// Atomic write via same-directory temp file + sync + rename.
    pub fn write_atomic(&self, path: impl AsRef<Path>) -> Result<(), ConfigError> {
        let path = path.as_ref();
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| ConfigError::new("config path has no file name"))?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let tmp = parent.join(format!(".{file_name}.tmp.{}", std::process::id()));
        let data = self.to_toml();
        let result = (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp)?;
            file.set_permissions(fs::Permissions::from_mode(0o644))?;
            file.write_all(data.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)
        })();
        if let Err(err) = result {
            let _ = fs::remove_file(&tmp);
            return Err(ConfigError::new(format!("write {}: {err}", path.display())));
        }
        Ok(())
    }
    pub fn set_tier(&mut self, tier: TierIntent) -> Result<(), ConfigError> {
        self.tier = tier;
        Ok(())
    }
    pub fn set_fan(&mut self, fan: FanMode) -> Result<(), ConfigError> {
        if let FanMode::Percent(n) = fan {
            if !(1..=100).contains(&n) {
                return Err(ConfigError::new(format!(
                    "fan percent {n} out of range 1..=100"
                )));
            }
        }
        self.fan = fan;
        Ok(())
    }
    pub fn set_pl(&mut self, pl: PlMode) -> Result<(), ConfigError> {
        if let PlMode::Manual(w) = pl {
            if !(PL_MIN_W..=PL_MAX_W).contains(&w) {
                return Err(ConfigError::new(format!(
                    "pl watts {w} out of range 3..=20"
                )));
            }
        }
        self.pl = pl;
        Ok(())
    }
    pub fn set_turbo(&mut self, turbo: TurboMode) -> Result<(), ConfigError> {
        self.turbo = turbo;
        Ok(())
    }
    pub fn set_firmware_handback(&mut self, enabled: bool) -> Result<(), ConfigError> {
        self.firmware_handback = enabled;
        Ok(())
    }
}
impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_toml())
    }
}

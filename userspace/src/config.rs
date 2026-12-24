//! Strict, std-only TOML subset parser and atomic writer for `/etc/sv/config.toml`.
pub use crate::model::Config;
use crate::model::{
    FanMode, FanTuning, PlMode, TierIntent, TurboMode, BOOTSTRAP_AT, PL_MAX_W, PL_MIN_W,
};
use std::collections::HashMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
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
fn parse_f64(raw: &str) -> Result<f64, ConfigError> {
    let s = raw.trim();
    let v: f64 = s
        .parse()
        .map_err(|_| ConfigError::new(format!("expected number, got {s}")))?;
    if !v.is_finite() {
        return Err(ConfigError::new(format!("expected finite number, got {s}")));
    }
    Ok(v)
}
fn get_bool(
    map: &HashMap<String, (String, usize)>,
    key: &str,
    section: &str,
) -> Result<Option<bool>, ConfigError> {
    match map.get(key) {
        Some((raw, line)) => parse_bool(raw)
            .map(Some)
            .map_err(|e| ConfigError::new(format!("line {line}: [{section}].{key}: {e}"))),
        None => Ok(None),
    }
}
fn get_f64(
    map: &HashMap<String, (String, usize)>,
    key: &str,
    section: &str,
) -> Result<Option<f64>, ConfigError> {
    match map.get(key) {
        Some((raw, line)) => parse_f64(raw)
            .map(Some)
            .map_err(|e| ConfigError::new(format!("line {line}: [{section}].{key}: {e}"))),
        None => Ok(None),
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
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| ConfigError::new(format!("line {line_no}: expected key = value")))?;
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
            check_keys(
                "governor",
                gov,
                &[
                    "tier",
                    "skin_trust",
                    "low",
                    "gap_reset",
                    "reassert_cool",
                    "reassert_quiet",
                    "bootstrap_at",
                    "pl_reassert",
                    "pl_step_interval",
                    "skin_gate_c",
                    "skin_gate_hyst_c",
                    "die_reflex_c",
                ],
            )?;
            if let Some(tier) = get_quoted(gov, "tier", "governor")? {
                cfg.tier = TierIntent::parse(tier).ok_or_else(|| {
                    ConfigError::new(format!(
                        "invalid tier '{tier}' (auto|power-saver|balanced|performance)"
                    ))
                })?;
            }
            if let Some(v) = get_bool(gov, "skin_trust", "governor")? {
                cfg.skin_trust = v;
            }
            if let Some(v) = get_int(gov, "low", "governor")? {
                if !(1..=60).contains(&v) {
                    return Err(ConfigError::new(format!("low {v} out of range 1..=60")));
                }
                cfg.low = v as i32;
            }
            if let Some(v) = get_int(gov, "gap_reset", "governor")? {
                if v <= 0 {
                    return Err(ConfigError::new("gap_reset must be positive"));
                }
                cfg.gap_reset = v as u64;
            }
            for (key, slot, default) in [
                ("reassert_cool", &mut cfg.reassert_cool, 300u64),
                ("reassert_quiet", &mut cfg.reassert_quiet, 1800),
                ("pl_reassert", &mut cfg.pl_reassert, 60),
                ("pl_step_interval", &mut cfg.pl_step_interval, 20),
            ] {
                if let Some(v) = get_int(gov, key, "governor")? {
                    if v <= 0 {
                        return Err(ConfigError::new(format!("{key} must be positive")));
                    }
                    *slot = v as u64;
                } else {
                    *slot = default;
                }
            }
            if let Some(raw) = gov.get("bootstrap_at") {
                let text = unquote(&raw.0).map_err(|e| {
                    ConfigError::new(format!("line {}: [governor].bootstrap_at: {e}", raw.1))
                })?;
                let trimmed = text.trim();
                let mut points = Vec::new();
                if !trimmed.is_empty() {
                    for part in trimmed.split(',') {
                        let p = part.trim().parse::<u64>().map_err(|_| {
                            ConfigError::new(format!(
                                "line {}: [governor].bootstrap_at: bad point '{part}'",
                                raw.1
                            ))
                        })?;
                        if p == 0 || p > 3600 {
                            return Err(ConfigError::new(format!(
                                "line {}: [governor].bootstrap_at point {p} out of range 1..=3600",
                                raw.1
                            )));
                        }
                        if points.last().is_some_and(|last| *last >= p) {
                            return Err(ConfigError::new(
                                "bootstrap_at must be strictly ascending",
                            ));
                        }
                        points.push(p);
                    }
                }
                cfg.bootstrap_at = points;
            }
            if let Some(raw) = gov.get("skin_gate_c") {
                let s = raw.0.trim();
                let value = if s.starts_with('"') {
                    match unquote(s).map_err(|e| {
                        ConfigError::new(format!("line {}: [governor].skin_gate_c: {e}", raw.1))
                    })? {
                        "off" | "" => None,
                        other => Some(parse_int(other).map_err(|e| {
                            ConfigError::new(format!("line {}: [governor].skin_gate_c: {e}", raw.1))
                        })? as i32),
                    }
                } else if s.is_empty() || s == "off" {
                    None
                } else {
                    Some(parse_int(s).map_err(|e| {
                        ConfigError::new(format!("line {}: [governor].skin_gate_c: {e}", raw.1))
                    })? as i32)
                };
                if let Some(v) = value {
                    if !(1..=60).contains(&v) {
                        return Err(ConfigError::new(format!(
                            "skin_gate_c {v} out of range 1..=60"
                        )));
                    }
                }
                cfg.skin_gate_c = value;
            }
            if let Some(v) = get_int(gov, "skin_gate_hyst_c", "governor")? {
                if !(0..=40).contains(&v) {
                    return Err(ConfigError::new(format!(
                        "skin_gate_hyst_c {v} out of range 0..=40"
                    )));
                }
                cfg.skin_gate_hyst_c = v as i32;
            }
            if let Some(v) = get_int(gov, "die_reflex_c", "governor")? {
                if !(1..=100).contains(&v) {
                    return Err(ConfigError::new(format!(
                        "die_reflex_c {v} out of range 1..=100"
                    )));
                }
                cfg.die_reflex_c = v as i32;
            }
        }
        if let Some(fan) = sections.get("fan") {
            check_keys(
                "fan",
                fan,
                &[
                    "mode",
                    "percent",
                    "duty_min",
                    "duty_max",
                    "target_c",
                    "target_c_balanced",
                    "target_c_performance",
                    "target_idle_c",
                    "idle_power_w",
                    "load_power_w",
                    "idle_dwell_s",
                    "load_dwell_s",
                    "load_kick_pct",
                    "deadband_c",
                    "kp_pct_c",
                    "ki_centi_pct_c",
                    "release_bleed_centi_pct",
                    "rate_pct",
                    "die_target_c",
                    "die_scale",
                ],
            )?;
            let mode = get_quoted(fan, "mode", "fan")?.unwrap_or("auto");
            let percent = get_int(fan, "percent", "fan")?;
            cfg.fan = match mode {
                "auto" | "cool" | "quiet" | "pi" if percent.is_some() => {
                    return Err(ConfigError::new(format!(
                        "stale percent is not allowed for fan mode '{mode}'"
                    )));
                }
                "auto" => FanMode::Auto,
                "cool" => FanMode::Cool,
                "quiet" => FanMode::Quiet,
                "pi" => FanMode::Pi,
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
                        "invalid fan mode '{other}' (auto|quiet|cool|percent|pi)"
                    )));
                }
            };
            let t = &mut cfg.fan_tuning;
            if let Some(v) = get_int(fan, "duty_min", "fan")? {
                t.duty_min = u8::try_from(v)
                    .map_err(|_| ConfigError::new("duty_min out of range 0..=100"))?;
            }
            if let Some(v) = get_int(fan, "duty_max", "fan")? {
                t.duty_max = u8::try_from(v)
                    .map_err(|_| ConfigError::new("duty_max out of range 0..=100"))?;
            }
            for (key, slot) in [
                ("target_c", &mut t.target_c),
                ("target_c_balanced", &mut t.target_c_balanced),
                ("target_c_performance", &mut t.target_c_performance),
                ("target_idle_c", &mut t.target_idle_c),
                ("deadband_c", &mut t.deadband_c),
                ("kp_pct_c", &mut t.kp_pct_c),
                ("ki_centi_pct_c", &mut t.ki_centi_pct_c),
                ("die_target_c", &mut t.die_target_c),
                ("die_scale", &mut t.die_scale),
            ] {
                if let Some(v) = get_int(fan, key, "fan")? {
                    *slot = v as i32;
                }
            }
            if let Some(v) = get_int(fan, "release_bleed_centi_pct", "fan")? {
                t.release_bleed_centi_pct = u16::try_from(v)
                    .map_err(|_| ConfigError::new("release_bleed_centi_pct out of range"))?;
            }
            if let Some(v) = get_int(fan, "rate_pct", "fan")? {
                t.rate_pct =
                    u8::try_from(v).map_err(|_| ConfigError::new("rate_pct out of range"))?;
            }
            if let Some(v) = get_int(fan, "load_kick_pct", "fan")? {
                t.load_kick_pct =
                    u8::try_from(v).map_err(|_| ConfigError::new("load_kick_pct out of range"))?;
            }
            if let Some(v) = get_int(fan, "idle_dwell_s", "fan")? {
                if v < 0 {
                    return Err(ConfigError::new("idle_dwell_s must be non-negative"));
                }
                t.idle_dwell_s = v as u64;
            }
            if let Some(v) = get_int(fan, "load_dwell_s", "fan")? {
                if v < 0 {
                    return Err(ConfigError::new("load_dwell_s must be non-negative"));
                }
                t.load_dwell_s = v as u64;
            }
            if let Some(v) = get_f64(fan, "idle_power_w", "fan")? {
                if v < 0.0 {
                    return Err(ConfigError::new("idle_power_w must be non-negative"));
                }
                t.idle_power_w = v;
            }
            if let Some(v) = get_f64(fan, "load_power_w", "fan")? {
                if v < 0.0 {
                    return Err(ConfigError::new("load_power_w must be non-negative"));
                }
                t.load_power_w = v;
            }
            if t.duty_min > t.duty_max || t.duty_max > 100 {
                return Err(ConfigError::new(format!(
                    "fan duty range {}=>{} invalid (must be 0..=100 with min<=max)",
                    t.duty_min, t.duty_max
                )));
            }
            if !(0..=100).contains(&t.kp_pct_c) {
                return Err(ConfigError::new(format!(
                    "kp_pct_c {} out of range 0..=100",
                    t.kp_pct_c
                )));
            }
            if !(0..=10_000).contains(&t.ki_centi_pct_c) {
                return Err(ConfigError::new(format!(
                    "ki_centi_pct_c {} out of range 0..=10000",
                    t.ki_centi_pct_c
                )));
            }
            if t.release_bleed_centi_pct > 10_000 {
                return Err(ConfigError::new("release_bleed_centi_pct out of range"));
            }
            if !(1..=100).contains(&t.rate_pct) {
                return Err(ConfigError::new(format!(
                    "rate_pct {} out of range 1..=100",
                    t.rate_pct
                )));
            }
            if t.deadband_c < 0 || t.die_scale < 1 {
                return Err(ConfigError::new("invalid fan tuning range"));
            }
        }
        if let Some(pl) = sections.get("pl") {
            check_keys(
                "pl",
                pl,
                &[
                    "mode",
                    "watts",
                    "pl1",
                    "pl2",
                    "vendor_perf",
                    "vendor_min_busy_pct",
                    "vendor_vr_fallback_c",
                ],
            )?;
            let mode = get_quoted(pl, "mode", "pl")?.unwrap_or("auto");
            let watts = get_int(pl, "watts", "pl")?;
            let pl1 = get_int(pl, "pl1", "pl")?;
            let pl2 = get_int(pl, "pl2", "pl")?;
            cfg.pl = match mode {
                "auto" => {
                    if watts.is_some() {
                        return Err(ConfigError::new(
                            "stale watts is not allowed for pl mode 'auto'",
                        ));
                    }
                    if pl1.is_some() || pl2.is_some() {
                        return Err(ConfigError::new(
                            "stale pl1/pl2 is not allowed for pl mode 'auto'",
                        ));
                    }
                    PlMode::Auto
                }
                "manual" => {
                    let check = |value: i64, name: &str| -> Result<u8, ConfigError> {
                        if !(i64::from(PL_MIN_W)..=i64::from(PL_MAX_W)).contains(&value) {
                            return Err(ConfigError::new(format!(
                                "pl {name} {value} out of range 3..=20"
                            )));
                        }
                        Ok(value as u8)
                    };
                    match (watts, pl1, pl2) {
                        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
                            return Err(ConfigError::new(
                                "pl mode 'manual' accepts either watts or pl1+pl2, not both",
                            ));
                        }
                        (Some(w), None, None) => PlMode::Manual(check(w, "watts")?),
                        (None, Some(a), Some(b)) => {
                            let a = check(a, "pl1")?;
                            let b = check(b, "pl2")?;
                            PlMode::from_pair(a, b)
                        }
                        (None, Some(_), None) | (None, None, Some(_)) => {
                            return Err(ConfigError::new(
                                "pl mode 'manual' requires both pl1 and pl2 (or watts)",
                            ));
                        }
                        (None, None, None) => {
                            return Err(ConfigError::new(
                                "pl mode 'manual' requires watts in 3..=20 or pl1 and pl2 in 3..=20",
                            ));
                        }
                    }
                }
                other => {
                    return Err(ConfigError::new(format!(
                        "invalid pl mode '{other}' (auto|manual)"
                    )));
                }
            };
            let mut vendor_explicit = false;
            if let Some(v) = get_bool(pl, "vendor_perf", "pl")? {
                cfg.vendor_perf = v;
                vendor_explicit = true;
            }
            if !vendor_explicit && cfg.pl.is_manual() {
                // Manual PL cannot use vendor_perf; explicit vendor_perf=true still fails below.
                cfg.vendor_perf = false;
            }
            if let Some(v) = get_int(pl, "vendor_min_busy_pct", "pl")? {
                if !(0..=100).contains(&v) {
                    return Err(ConfigError::new(format!(
                        "vendor_min_busy_pct {v} out of range 0..=100"
                    )));
                }
                cfg.vendor_min_busy_pct = v as u8;
            }
            if let Some(v) = get_int(pl, "vendor_vr_fallback_c", "pl")? {
                if !(1..=100).contains(&v) {
                    return Err(ConfigError::new(format!(
                        "vendor_vr_fallback_c {v} out of range 1..=100"
                    )));
                }
                cfg.vendor_vr_fallback_c = v as i32;
            }
            if cfg.vendor_perf && cfg.pl.is_manual() {
                return Err(ConfigError::new(
                    "vendor_perf is only allowed with [pl] mode = \"auto\"",
                ));
            }
        }
        if let Some(turbo) = sections.get("turbo") {
            check_keys("turbo", turbo, &["mode"])?;
            if let Some(mode) = get_quoted(turbo, "mode", "turbo")? {
                cfg.turbo = TurboMode::parse(mode).ok_or_else(|| {
                    ConfigError::new(format!("invalid turbo mode '{mode}' (auto|on|off)"))
                })?;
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
        out.push_str(&format!(
            "firmware_handback = {}\n\n",
            self.firmware_handback
        ));
        out.push_str("[governor]\n");
        out.push_str(&format!("tier = \"{}\"\n", self.tier.as_str()));
        if !self.skin_trust {
            out.push_str("skin_trust = false\n");
        }
        if self.low != 40 {
            out.push_str(&format!("low = {}\n", self.low));
        }
        if self.gap_reset != 30 {
            out.push_str(&format!("gap_reset = {}\n", self.gap_reset));
        }
        if self.reassert_cool != 300 {
            out.push_str(&format!("reassert_cool = {}\n", self.reassert_cool));
        }
        if self.reassert_quiet != 1800 {
            out.push_str(&format!("reassert_quiet = {}\n", self.reassert_quiet));
        }
        if self.bootstrap_at != BOOTSTRAP_AT {
            let list: Vec<String> = self.bootstrap_at.iter().map(u64::to_string).collect();
            out.push_str(&format!("bootstrap_at = \"{}\"\n", list.join(",")));
        }
        if self.pl_reassert != 60 {
            out.push_str(&format!("pl_reassert = {}\n", self.pl_reassert));
        }
        if self.pl_step_interval != 20 {
            out.push_str(&format!("pl_step_interval = {}\n", self.pl_step_interval));
        }
        if self.skin_gate_c != Some(42) {
            match self.skin_gate_c {
                Some(v) => out.push_str(&format!("skin_gate_c = {v}\n")),
                None => out.push_str("skin_gate_c = \"off\"\n"),
            }
        }
        if self.skin_gate_hyst_c != 3 {
            out.push_str(&format!("skin_gate_hyst_c = {}\n", self.skin_gate_hyst_c));
        }
        if self.die_reflex_c != 92 {
            out.push_str(&format!("die_reflex_c = {}\n", self.die_reflex_c));
        }
        out.push_str("\n[fan]\n");
        out.push_str(&format!("mode = \"{}\"\n", self.fan.mode_name()));
        if let FanMode::Percent(n) = self.fan {
            out.push_str(&format!("percent = {n}\n"));
        }
        let t = &self.fan_tuning;
        let d = FanTuning::default();
        for (name, differs, value) in [
            ("duty_min", t.duty_min != d.duty_min, t.duty_min.to_string()),
            ("duty_max", t.duty_max != d.duty_max, t.duty_max.to_string()),
            ("target_c", t.target_c != d.target_c, t.target_c.to_string()),
            (
                "target_c_balanced",
                t.target_c_balanced != d.target_c_balanced,
                t.target_c_balanced.to_string(),
            ),
            (
                "target_c_performance",
                t.target_c_performance != d.target_c_performance,
                t.target_c_performance.to_string(),
            ),
            (
                "target_idle_c",
                t.target_idle_c != d.target_idle_c,
                t.target_idle_c.to_string(),
            ),
            (
                "idle_power_w",
                t.idle_power_w != d.idle_power_w,
                format!("{}", t.idle_power_w),
            ),
            (
                "load_power_w",
                t.load_power_w != d.load_power_w,
                format!("{}", t.load_power_w),
            ),
            (
                "idle_dwell_s",
                t.idle_dwell_s != d.idle_dwell_s,
                t.idle_dwell_s.to_string(),
            ),
            (
                "load_dwell_s",
                t.load_dwell_s != d.load_dwell_s,
                t.load_dwell_s.to_string(),
            ),
            (
                "load_kick_pct",
                t.load_kick_pct != d.load_kick_pct,
                t.load_kick_pct.to_string(),
            ),
            (
                "deadband_c",
                t.deadband_c != d.deadband_c,
                t.deadband_c.to_string(),
            ),
            ("kp_pct_c", t.kp_pct_c != d.kp_pct_c, t.kp_pct_c.to_string()),
            (
                "ki_centi_pct_c",
                t.ki_centi_pct_c != d.ki_centi_pct_c,
                t.ki_centi_pct_c.to_string(),
            ),
            (
                "release_bleed_centi_pct",
                t.release_bleed_centi_pct != d.release_bleed_centi_pct,
                t.release_bleed_centi_pct.to_string(),
            ),
            ("rate_pct", t.rate_pct != d.rate_pct, t.rate_pct.to_string()),
            (
                "die_target_c",
                t.die_target_c != d.die_target_c,
                t.die_target_c.to_string(),
            ),
            (
                "die_scale",
                t.die_scale != d.die_scale,
                t.die_scale.to_string(),
            ),
        ] {
            if differs {
                out.push_str(&format!("{name} = {value}\n"));
            }
        }
        out.push_str("\n[pl]\n");
        out.push_str(&format!("mode = \"{}\"\n", self.pl.mode_name()));
        match self.pl {
            PlMode::Manual(w) => out.push_str(&format!("watts = {w}\n")),
            PlMode::ManualPair { pl1, pl2 } => {
                out.push_str(&format!("pl1 = {pl1}\n"));
                out.push_str(&format!("pl2 = {pl2}\n"));
            }
            PlMode::Auto => {}
        }
        out.push_str(&format!("vendor_perf = {}\n", self.vendor_perf));
        if self.vendor_min_busy_pct != 50 {
            out.push_str(&format!(
                "vendor_min_busy_pct = {}\n",
                self.vendor_min_busy_pct
            ));
        }
        if self.vendor_vr_fallback_c != 55 {
            out.push_str(&format!(
                "vendor_vr_fallback_c = {}\n",
                self.vendor_vr_fallback_c
            ));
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
        let normalized = match pl {
            PlMode::Auto => PlMode::Auto,
            PlMode::Manual(w) => {
                if !(PL_MIN_W..=PL_MAX_W).contains(&w) {
                    return Err(ConfigError::new(format!(
                        "pl watts {w} out of range 3..=20"
                    )));
                }
                PlMode::Manual(w)
            }
            PlMode::ManualPair { pl1, pl2 } => {
                for (name, w) in [("pl1", pl1), ("pl2", pl2)] {
                    if !(PL_MIN_W..=PL_MAX_W).contains(&w) {
                        return Err(ConfigError::new(format!(
                            "pl {name} {w} out of range 3..=20"
                        )));
                    }
                }
                PlMode::from_pair(pl1, pl2)
            }
        };
        if normalized.is_manual() && self.vendor_perf {
            return Err(ConfigError::new("vendor_perf requires pl mode auto"));
        }
        self.pl = normalized;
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

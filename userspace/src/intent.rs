//! Pure three-state reads and merge for `/var/lib/sv/{tier,mode,turbo}` and the
//! manual-fan marker (no system paths touched in tests).
use crate::backend::{
    BoundedRead, MAX_INTENT_BYTES, bounded_reason, invalid_value_message, read_bounded_regular,
};
pub use crate::epp::{
    CHECK_NAME as LEVER_CHECK_NAME, CPU_ROOT, EPP_REL as LEVER_REL,
    all_nodes_consistent as lever_nodes_consistent, desired_lever as lever_desired,
};
use crate::model::{Tier, TierIntent, TurboMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicySource {
    Missing,
    File,
    Invalid,
}
impl PolicySource {
    pub const fn as_str(self) -> &'static str {
        match self {
            PolicySource::Missing => "missing",
            PolicySource::File => "file",
            PolicySource::Invalid => "invalid",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicyRead {
    Missing,
    Value(String),
    Invalid(String),
}
impl PolicyRead {
    pub fn from_text(text: &str) -> Self {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            PolicyRead::Invalid("empty".to_owned())
        } else {
            PolicyRead::Value(trimmed.to_owned())
        }
    }
    pub fn from_io(result: Result<String, std::io::Error>) -> Self {
        match result {
            Ok(text) => Self::from_text(&text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => PolicyRead::Missing,
            Err(err) => PolicyRead::Invalid(err.to_string()),
        }
    }
    pub fn from_path(path: &std::path::Path) -> Self {
        Self::from_bounded(read_bounded_regular(path, MAX_INTENT_BYTES))
    }
    pub fn from_bounded(read: BoundedRead) -> Self {
        match read {
            BoundedRead::Missing => PolicyRead::Missing,
            BoundedRead::Value(text) => Self::from_text(&text),
            BoundedRead::Invalid(reason) => PolicyRead::Invalid(bounded_reason(&reason)),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlMode {
    System,
    Sv,
}
impl ControlMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            ControlMode::System => "system",
            ControlMode::Sv => "sv",
        }
    }
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "system" => Some(ControlMode::System),
            "sv" => Some(ControlMode::Sv),
            _ => None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierRead {
    pub value: TierIntent,
    pub source: PolicySource,
    pub error: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlRead {
    pub value: ControlMode,
    pub source: PolicySource,
    pub error: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurboRead {
    pub value: TurboMode,
    pub source: PolicySource,
    pub error: Option<String>,
}
pub fn classify_tier(read: PolicyRead) -> TierRead {
    match read {
        PolicyRead::Missing => TierRead {
            value: TierIntent::Auto,
            source: PolicySource::Missing,
            error: None,
        },
        PolicyRead::Invalid(reason) => TierRead {
            value: TierIntent::Fixed(Tier::Balanced),
            source: PolicySource::Invalid,
            error: Some(bounded_reason(&format!("intent file invalid: {reason}"))),
        },
        PolicyRead::Value(raw) => match TierIntent::parse(&raw) {
            Some(value) => TierRead {
                value,
                source: PolicySource::File,
                error: None,
            },
            None => TierRead {
                value: TierIntent::Fixed(Tier::Balanced),
                source: PolicySource::Invalid,
                error: Some(invalid_value_message("intent file invalid", &raw)),
            },
        },
    }
}
pub fn classify_mode(read: PolicyRead, firmware_handback: bool) -> ControlRead {
    let default_mode = if firmware_handback {
        ControlMode::System
    } else {
        ControlMode::Sv
    };
    match read {
        PolicyRead::Missing => ControlRead {
            value: default_mode,
            source: PolicySource::Missing,
            error: None,
        },
        PolicyRead::Invalid(reason) => ControlRead {
            value: ControlMode::System,
            source: PolicySource::Invalid,
            error: Some(bounded_reason(&format!("mode file invalid: {reason}"))),
        },
        PolicyRead::Value(raw) => match ControlMode::parse(&raw) {
            Some(value) => ControlRead {
                value,
                source: PolicySource::File,
                error: None,
            },
            None => ControlRead {
                value: ControlMode::System,
                source: PolicySource::Invalid,
                error: Some(invalid_value_message("mode file invalid", &raw)),
            },
        },
    }
}
pub fn classify_turbo(read: PolicyRead, config_turbo: TurboMode) -> TurboRead {
    match read {
        PolicyRead::Missing => TurboRead {
            value: config_turbo,
            source: PolicySource::Missing,
            error: None,
        },
        PolicyRead::Invalid(reason) => TurboRead {
            value: TurboMode::Off,
            source: PolicySource::Invalid,
            error: Some(bounded_reason(&format!("turbo file invalid: {reason}"))),
        },
        PolicyRead::Value(raw) => match TurboMode::parse(&raw) {
            Some(value) => TurboRead {
                value,
                source: PolicySource::File,
                error: None,
            },
            None => TurboRead {
                value: TurboMode::Off,
                source: PolicySource::Invalid,
                error: Some(invalid_value_message("turbo file invalid", &raw)),
            },
        },
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergedPolicy {
    pub tier: TierIntent,
    pub mode: ControlMode,
    pub turbo: TurboMode,
    pub tier_source: PolicySource,
    pub mode_source: PolicySource,
    pub turbo_source: PolicySource,
    pub errors: Vec<String>,
}
/// Valid files override config; missing keeps config default; invalid picks the
/// conservative valid value and carries an error.
pub fn merge_policy(
    firmware_handback: bool,
    config_tier: TierIntent,
    config_turbo: TurboMode,
    tier_read: PolicyRead,
    mode_read: PolicyRead,
    turbo_read: PolicyRead,
) -> MergedPolicy {
    let mode = classify_mode(mode_read, firmware_handback);
    let tier = match tier_read {
        PolicyRead::Missing => TierRead {
            value: config_tier,
            source: PolicySource::Missing,
            error: None,
        },
        other => classify_tier(other),
    };
    let turbo = match turbo_read {
        PolicyRead::Missing => TurboRead {
            value: config_turbo,
            source: PolicySource::Missing,
            error: None,
        },
        other => classify_turbo(other, config_turbo),
    };
    let mut errors = Vec::new();
    if let Some(e) = tier.error {
        errors.push(e);
    }
    if let Some(e) = mode.error {
        errors.push(e);
    }
    if let Some(e) = turbo.error {
        errors.push(e);
    }
    MergedPolicy {
        tier: tier.value,
        mode: mode.value,
        turbo: turbo.value,
        tier_source: tier.source,
        mode_source: mode.source,
        turbo_source: turbo.source,
        errors,
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManualFan {
    Active(u8),
    Inactive,
    Invalid(String),
}
impl ManualFan {
    pub fn is_active(&self) -> bool {
        matches!(self, ManualFan::Active(_))
    }
    pub fn speed(&self) -> Option<u8> {
        match self {
            ManualFan::Active(speed) => Some(*speed),
            ManualFan::Inactive | ManualFan::Invalid(_) => None,
        }
    }
    pub fn warning(&self) -> Option<String> {
        match self {
            ManualFan::Invalid(reason) => Some(bounded_reason(&format!(
                "manual-fan marker invalid: {reason}"
            ))),
            _ => None,
        }
    }
}
/// Marker truth table: only a valid current-boot marker (speed 1..=100) owns the fan.
pub fn classify_manual_fan(
    text: Option<&str>,
    current_boot_id: Option<&str>,
    now: u64,
) -> ManualFan {
    let Some(text) = text else {
        return ManualFan::Inactive;
    };
    if text.trim().is_empty() {
        return ManualFan::Invalid("empty".to_owned());
    }
    let mut boottime: Option<Result<u64, ()>> = None;
    let mut boot_id: Option<String> = None;
    let mut speed: Option<Result<u8, ()>> = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("boottime=") {
            boottime = Some(value.trim().parse::<u64>().map_err(|_| ()));
        } else if let Some(value) = line.strip_prefix("boot_id=") {
            let value = value.trim();
            boot_id = (!value.is_empty()).then(|| value.to_owned());
        } else if let Some(value) = line.strip_prefix("speed=") {
            speed = Some(value.trim().parse::<u8>().map_err(|_| ()));
        }
    }
    let Some(boottime) = boottime else {
        return ManualFan::Invalid("no boottime".to_owned());
    };
    let Ok(boottime) = boottime else {
        return ManualFan::Invalid("bad boottime".to_owned());
    };
    if boottime > now.saturating_add(2) {
        return ManualFan::Inactive;
    }
    if boot_id.is_none() {
        return ManualFan::Invalid("no boot_id".to_owned());
    }
    if let (Some(stamp), Some(current)) = (boot_id.as_deref(), current_boot_id)
        && stamp != current
    {
        return ManualFan::Inactive;
    }
    match speed {
        Some(Ok(speed @ 1..=100)) => ManualFan::Active(speed),
        Some(Ok(0)) | Some(Err(_)) => ManualFan::Invalid("bad speed".to_owned()),
        Some(Ok(_)) => ManualFan::Invalid("speed out of range".to_owned()),
        None => ManualFan::Invalid("no speed".to_owned()),
    }
}

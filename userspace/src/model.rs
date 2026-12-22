//! Domain types and safety/behavior constants shared by the remaining modules.
use std::fmt;
pub const PL_MIN_W: u8 = 3;
pub const PL_MAX_W: u8 = 20;
pub const BATTERY_CAP_W: u8 = 10;
pub const TIER_ENVELOPE_POWER_SAVER_W: u8 = 10;
pub const TIER_ENVELOPE_BALANCED_W: u8 = 17;
pub const TIER_ENVELOPE_PERFORMANCE_W: u8 = 20;
pub const AUTO_ENTRY_S: u64 = 10;
pub const AUTO_EXIT_S: u64 = 60;
pub const AUTO_MIN_UP_S: u64 = 5;
pub const AUTO_MIN_DOWN_S: u64 = 60;
pub const BUSY_THRESHOLD_PCT: u8 = 50;
pub const CURVE_COOL_BYTE: u8 = 0x00;
pub const CURVE_QUIET_BYTE: u8 = 0x05;
pub const CURVE_SKIN_GATE_C: f32 = 42.0;
pub const CURVE_SKIN_HYST_C: f32 = 3.0;
pub const CURVE_DIE_REFLEX_C: f32 = 92.0;
pub const TURBO_DIE_ALLOW_C: f32 = 78.0;
pub const TURBO_SKIN_ALLOW_C: f32 = 40.0;
pub const TURBO_VR_ALLOW_C: f32 = 48.0;
pub const TURBO_DIE_DENY_C: f32 = 85.0;
pub const TURBO_SKIN_DENY_C: f32 = 43.0;
pub const TURBO_VR_DENY_C: f32 = 52.0;
pub const TURBO_RECOVER_S: u64 = 30;
pub const PL_STEP_INTERVAL_S: u64 = 20;
pub const PL_UP_INTERVAL_S: u64 = 60;
pub const PL_UP_FAST_S: u64 = 20;
pub const PL_FAR_VR_C: f32 = 43.0;
pub const PL_ROOM_HYST_C: f32 = 2.0;
pub const SAFETY_SKIN_MAX_C: f32 = 43.0;
pub const SAFETY_VR_MAX_C: f32 = 52.0;
pub const SAFETY_DIE_MAX_C: f32 = 90.0;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier { PowerSaver, Balanced, Performance }
impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::PowerSaver => "power-saver",
            Tier::Balanced => "balanced",
            Tier::Performance => "performance",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "power-saver" => Some(Tier::PowerSaver),
            "balanced" => Some(Tier::Balanced),
            "performance" => Some(Tier::Performance),
            _ => None,
        }
    }
}
impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierIntent { Auto, Fixed(Tier) }
impl TierIntent {
    pub fn as_str(self) -> &'static str {
        match self {
            TierIntent::Auto => "auto",
            TierIntent::Fixed(tier) => tier.as_str(),
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        if value == "auto" {
            Some(TierIntent::Auto)
        } else {
            Tier::parse(value).map(TierIntent::Fixed)
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve { Cool, Quiet }
impl Curve {
    pub fn as_str(self) -> &'static str {
        match self {
            Curve::Cool => "cool",
            Curve::Quiet => "quiet",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "cool" => Some(Curve::Cool),
            "quiet" => Some(Curve::Quiet),
            _ => None,
        }
    }
    /// ECM curve byte written via EC88(0x79, byte, 0).
    pub const fn byte(self) -> u8 {
        match self {
            Curve::Cool => CURVE_COOL_BYTE,
            Curve::Quiet => CURVE_QUIET_BYTE,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanMode { Auto, Cool, Quiet, Percent(u8) }
impl FanMode {
    pub fn mode_name(self) -> &'static str {
        match self {
            FanMode::Auto => "auto",
            FanMode::Cool => "cool",
            FanMode::Quiet => "quiet",
            FanMode::Percent(_) => "percent",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlMode { Auto, Manual(u8) }
impl PlMode {
    pub fn mode_name(self) -> &'static str {
        match self {
            PlMode::Auto => "auto",
            PlMode::Manual(_) => "manual",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurboMode { Auto, On, Off }
impl TurboMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TurboMode::Auto => "auto",
            TurboMode::On => "on",
            TurboMode::Off => "off",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(TurboMode::Auto),
            "on" => Some(TurboMode::On),
            "off" => Some(TurboMode::Off),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub version: u8,
    pub firmware_handback: bool,
    pub tier: TierIntent,
    pub fan: FanMode,
    pub pl: PlMode,
    pub turbo: TurboMode,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            firmware_handback: false,
            tier: TierIntent::Auto,
            fan: FanMode::Auto,
            pl: PlMode::Auto,
            turbo: TurboMode::Auto,
        }
    }
}

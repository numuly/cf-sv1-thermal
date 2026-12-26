//! Domain types and safety/behavior constants shared by the remaining modules.
use std::fmt;
/// Monotonic/tick seconds wrapper (clock is always injected for tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct BootTime(pub u64);
impl BootTime {
    pub const fn saturating_since(self, earlier: Self) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}
pub const RETRY_BACKOFF_S: u64 = 60;
pub const REASSERT_COOL_S: u64 = 300;
pub const REASSERT_QUIET_S: u64 = 1800;
pub const GAP_RESET_S: u64 = 30;
pub const RESUME_MONOTONIC_BIAS_S: u64 = 3;
pub const SKIN_LOW_C: f32 = 40.0;
pub const BOOTSTRAP_AT: [u64; 2] = [45, 180];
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
pub const PL_ROOM_C: f32 = 47.0;
pub const PL_ROOM_HYST_C: f32 = 2.0;
pub const PL_DUTY_STABLE_PCT: u8 = 2;
pub const PL_FAR_VR_C: f32 = PL_ROOM_C - 2.0 * PL_ROOM_HYST_C;
pub const SAFETY_SKIN_MAX_C: f32 = 43.0;
pub const SAFETY_VR_MAX_C: f32 = 52.0;
pub const SAFETY_DIE_MAX_C: f32 = 90.0;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    PowerSaver,
    Balanced,
    Performance,
}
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
pub enum TierIntent {
    Auto,
    Fixed(Tier),
}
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
pub enum Curve {
    Cool,
    Quiet,
}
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
pub enum FanMode {
    Auto,
    Cool,
    Quiet,
    Percent(u8),
    Pi,
}
impl FanMode {
    pub fn mode_name(self) -> &'static str {
        match self {
            FanMode::Auto => "auto",
            FanMode::Cool => "cool",
            FanMode::Quiet => "quiet",
            FanMode::Percent(_) => "percent",
            FanMode::Pi => "pi",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlMode {
    Auto,
    /// Symmetric manual cap (PL1 == PL2 == w).
    Manual(u8),
    /// Asymmetric manual pair (PL1 sustained, PL2 short-term); only 3..=20 each.
    ManualPair {
        pl1: u8,
        pl2: u8,
    },
}
impl PlMode {
    pub fn mode_name(self) -> &'static str {
        match self {
            PlMode::Auto => "auto",
            PlMode::Manual(_) | PlMode::ManualPair { .. } => "manual",
        }
    }
    pub const fn is_manual(self) -> bool {
        !matches!(self, PlMode::Auto)
    }
    /// Normalize equal values to the symmetric `Manual(w)` form.
    pub const fn from_pair(pl1: u8, pl2: u8) -> Self {
        if pl1 == pl2 {
            PlMode::Manual(pl1)
        } else {
            PlMode::ManualPair { pl1, pl2 }
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurboMode {
    Auto,
    On,
    Off,
}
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits1P2 {
    pub pl1_w: u8,
    pub pl2_w: u8,
}
impl Limits1P2 {
    pub const fn new(pl1_w: u8, pl2_w: u8) -> Self {
        Self { pl1_w, pl2_w }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct FanTuning {
    pub duty_min: u8,
    pub duty_max: u8,
    pub target_c: i32,
    pub target_c_balanced: i32,
    pub target_c_performance: i32,
    pub target_idle_c: i32,
    pub idle_power_w: f64,
    pub load_power_w: f64,
    pub idle_dwell_s: u64,
    pub load_dwell_s: u64,
    pub load_kick_pct: u8,
    pub deadband_c: i32,
    pub kp_pct_c: i32,
    pub ki_centi_pct_c: i32,
    pub release_bleed_centi_pct: u16,
    pub rate_pct: u8,
    pub die_target_c: i32,
    pub die_scale: i32,
}
impl Default for FanTuning {
    fn default() -> Self {
        Self {
            duty_min: 0,
            duty_max: 100,
            target_c: 34,
            target_c_balanced: 28,
            target_c_performance: 28,
            target_idle_c: 34,
            idle_power_w: 7.0,
            load_power_w: 10.0,
            idle_dwell_s: 30,
            load_dwell_s: 5,
            load_kick_pct: 30,
            deadband_c: 1,
            kp_pct_c: 6,
            ki_centi_pct_c: 20,
            release_bleed_centi_pct: 500,
            rate_pct: 5,
            die_target_c: 88,
            die_scale: 5,
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub version: u8,
    pub firmware_handback: bool,
    pub tier: TierIntent,
    pub fan: FanMode,
    pub pl: PlMode,
    pub turbo: TurboMode,
    pub skin_trust: bool,
    pub vendor_perf: bool,
    pub vendor_min_busy_pct: u8,
    pub vendor_vr_fallback_c: i32,
    pub low: i32,
    pub gap_reset: u64,
    pub reassert_cool: u64,
    pub reassert_quiet: u64,
    pub bootstrap_at: Vec<u64>,
    pub pl_reassert: u64,
    pub pl_step_interval: u64,
    pub skin_gate_c: Option<i32>,
    pub skin_gate_hyst_c: i32,
    pub die_reflex_c: i32,
    pub fan_tuning: FanTuning,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            firmware_handback: false,
            tier: TierIntent::Auto,
            fan: FanMode::Pi,
            pl: PlMode::Auto,
            turbo: TurboMode::Auto,
            skin_trust: true,
            vendor_perf: false,
            vendor_min_busy_pct: 50,
            vendor_vr_fallback_c: 55,
            low: 40,
            gap_reset: GAP_RESET_S,
            reassert_cool: REASSERT_COOL_S,
            reassert_quiet: REASSERT_QUIET_S,
            bootstrap_at: BOOTSTRAP_AT.to_vec(),
            pl_reassert: 60,
            pl_step_interval: 20,
            skin_gate_c: Some(42),
            skin_gate_hyst_c: 3,
            die_reflex_c: 92,
            fan_tuning: FanTuning::default(),
        }
    }
}

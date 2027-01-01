//! Pure, clock-free policy state machines (callers pass `now` seconds).
use crate::model::{
    AUTO_ENTRY_S, AUTO_EXIT_S, AUTO_MIN_DOWN_S, AUTO_MIN_UP_S, BATTERY_CAP_W, CURVE_DIE_REFLEX_C,
    CURVE_SKIN_GATE_C, CURVE_SKIN_HYST_C, Curve, FanMode, Limits1P2, PL_DUTY_STABLE_PCT, PL_MAX_W,
    PL_MIN_W, PlMode, TIER_ENVELOPE_BALANCED_W, TIER_ENVELOPE_PERFORMANCE_W,
    TIER_ENVELOPE_POWER_SAVER_W, TURBO_DIE_ALLOW_C, TURBO_DIE_DENY_C, TURBO_RECOVER_S,
    TURBO_SKIN_ALLOW_C, TURBO_SKIN_DENY_C, TURBO_VR_ALLOW_C, TURBO_VR_DENY_C, Tier, TurboMode,
};
pub fn battery_failsafe(on_battery: Option<bool>) -> bool {
    on_battery.unwrap_or(true)
}
/// Physical plausibility for a temperature reading (degrees C): present,
/// finite and non-negative. None, NaN, inf and negative values are invalid
/// and must be treated as sensor loss / not-safe (F-001).
pub fn temp_physically_valid(v: Option<f32>) -> bool {
    v.is_some_and(|x| x.is_finite() && x >= 0.0)
}
fn opt_temp_plausible(v: Option<f32>) -> bool {
    v.is_none() || temp_physically_valid(v)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoOutcome {
    pub tier: Tier,
    pub changed: bool,
    pub reason: &'static str,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoTier {
    pub tier: Tier,
    pub since: u64,
    pub entry_since: Option<u64>,
    pub exit_since: Option<u64>,
}
impl Default for AutoTier {
    fn default() -> Self {
        Self {
            tier: Tier::Balanced,
            since: 0,
            entry_since: None,
            exit_since: None,
        }
    }
}
impl AutoTier {
    pub fn new() -> Self {
        Self::default()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        now: u64,
        busy_cores: Option<u8>,
        ncpu: Option<u8>,
        on_battery: Option<bool>,
        manual_tier: Option<Tier>,
        mode_system: bool,
        sensor_lost: bool,
    ) -> AutoOutcome {
        if mode_system {
            return AutoOutcome {
                tier: self.tier,
                changed: false,
                reason: "hold (mode=system)",
            };
        }
        if let Some(tier) = manual_tier {
            return AutoOutcome {
                tier,
                changed: false,
                reason: "manual",
            };
        }
        if battery_failsafe(on_battery) {
            return AutoOutcome {
                tier: self.tier,
                changed: false,
                reason: "battery",
            };
        }
        if sensor_lost {
            return AutoOutcome {
                tier: self.tier,
                changed: false,
                reason: "hold (sensor lost)",
            };
        }
        let Some(cores) = ncpu.filter(|n| *n > 0) else {
            return AutoOutcome {
                tier: self.tier,
                changed: false,
                reason: "hold (no cores)",
            };
        };
        let Some(busy) = busy_cores else {
            return AutoOutcome {
                tier: self.tier,
                changed: false,
                reason: "hold (no busy)",
            };
        };
        let all_busy = busy == cores;
        if all_busy {
            self.exit_since = None;
            if self.tier != Tier::Performance {
                let start = *self.entry_since.get_or_insert(now);
                if now.saturating_sub(start) >= AUTO_ENTRY_S
                    && now.saturating_sub(self.since) >= AUTO_MIN_UP_S
                {
                    self.tier = Tier::Performance;
                    self.since = now;
                    self.entry_since = None;
                    return AutoOutcome {
                        tier: self.tier,
                        changed: true,
                        reason: "load",
                    };
                }
            } else {
                self.entry_since = None;
            }
        } else if self.tier == Tier::Performance {
            self.entry_since = None;
            let start = *self.exit_since.get_or_insert(now);
            if now.saturating_sub(start) >= AUTO_EXIT_S
                && now.saturating_sub(self.since) >= AUTO_MIN_DOWN_S
            {
                self.tier = Tier::Balanced;
                self.since = now;
                self.exit_since = None;
                return AutoOutcome {
                    tier: self.tier,
                    changed: true,
                    reason: "idle",
                };
            }
        } else {
            self.entry_since = None;
            self.exit_since = None;
        }
        AutoOutcome {
            tier: self.tier,
            changed: false,
            reason: "ok",
        }
    }
}
pub fn effective_tier(
    manual: Option<Tier>,
    auto_tier: Tier,
    on_battery: Option<bool>,
    mode_system: bool,
) -> Tier {
    if mode_system {
        Tier::Balanced
    } else if battery_failsafe(on_battery) {
        Tier::PowerSaver
    } else {
        manual.unwrap_or(auto_tier)
    }
}
pub fn tier_envelope_w(tier: Tier) -> u8 {
    match tier {
        Tier::PowerSaver => TIER_ENVELOPE_POWER_SAVER_W,
        Tier::Balanced => TIER_ENVELOPE_BALANCED_W,
        Tier::Performance => TIER_ENVELOPE_PERFORMANCE_W,
    }
}
pub fn effective_pl_w(mode: PlMode, effective_tier: Tier, on_battery: Option<bool>) -> u8 {
    let mut watts = match mode {
        PlMode::Manual(w) => w.clamp(PL_MIN_W, PL_MAX_W),
        // Pair's single-number view is the short-term (PL2) value, like the auto envelope.
        PlMode::ManualPair { pl2, .. } => pl2.clamp(PL_MIN_W, PL_MAX_W),
        PlMode::Auto => tier_envelope_w(effective_tier),
    };
    if battery_failsafe(on_battery) {
        watts = watts.min(BATTERY_CAP_W);
    }
    watts.clamp(PL_MIN_W, PL_MAX_W)
}
/// Dual PL1/PL2 output for P1 ABI: PL1=min(w,17), PL2=w; battery/unknown caps both 10 W.
pub fn applied_pl_limits(w: u8, on_battery: Option<bool>) -> Limits1P2 {
    let w = w.clamp(PL_MIN_W, PL_MAX_W);
    let pl1 = w.min(crate::model::TIER_ENVELOPE_BALANCED_W);
    let pl2 = w;
    if battery_failsafe(on_battery) {
        Limits1P2::new(
            pl1.clamp(PL_MIN_W, BATTERY_CAP_W),
            pl2.clamp(PL_MIN_W, BATTERY_CAP_W),
        )
    } else {
        Limits1P2::new(pl1.max(PL_MIN_W), pl2.max(PL_MIN_W))
    }
}
/// Fixed manual PL pair (each 3..=20 W); battery/unknown caps each value to 10 W (min 3).
pub fn manual_pair_limits(pl1: u8, pl2: u8, on_battery: Option<bool>) -> Limits1P2 {
    let cap = |w: u8| {
        let mut v = w.clamp(PL_MIN_W, PL_MAX_W);
        if battery_failsafe(on_battery) {
            v = v.clamp(PL_MIN_W, BATTERY_CAP_W);
        }
        v
    };
    Limits1P2::new(cap(pl1), cap(pl2))
}
/// Manual mode limits for either the symmetric or asymmetric representation.
pub fn manual_mode_limits(mode: PlMode, on_battery: Option<bool>) -> Option<Limits1P2> {
    match mode {
        PlMode::Auto => None,
        PlMode::Manual(w) => Some(manual_pair_limits(w, w, on_battery)),
        PlMode::ManualPair { pl1, pl2 } => Some(manual_pair_limits(pl1, pl2, on_battery)),
    }
}
/// Fixed manual PL keeps the legacy symmetric pair (w,w), capped at 10 W on battery.
/// Legacy single continuous watts helper used by the `power1_cap` fallback path.
pub fn applied_pl_fallback_w(limits: Limits1P2) -> u8 {
    limits.pl1_w.min(limits.pl2_w).clamp(PL_MIN_W, PL_MAX_W)
}
/// Legacy ±2% duty-stability gate: only continuous/PI fan duty both known counts;
/// (None, None) keeps curve/no-fan control non-blocking, one-sided unknown is unstable.
pub fn pl_duty_stable(prev: Option<u8>, current: Option<u8>) -> bool {
    match (prev, current) {
        (Some(a), Some(b)) => a.abs_diff(b) < PL_DUTY_STABLE_PCT,
        (None, None) => true,
        _ => false,
    }
}
pub fn pl_envelope_step(
    ceiling: u8,
    current: u8,
    vr: Option<f32>,
    die: Option<f32>,
    floor: u8,
    up_allowed: bool,
    hysteresis: bool,
) -> u8 {
    let hi = ceiling;
    let lo = floor.min(hi);
    let start = current.clamp(lo, hi);
    let next = match (vr, die) {
        (Some(v), Some(d)) if v >= 52.0 || d >= 92.0 => start.saturating_sub(3),
        (Some(v), Some(d)) if v >= 50.0 || d >= 88.0 => start.saturating_sub(1),
        (Some(v), Some(d))
            if up_allowed && d <= 85.0 && v <= if hysteresis { 45.0 } else { 47.0 } =>
        {
            start.saturating_add(1)
        }
        _ => start,
    };
    next.clamp(lo, hi)
}
pub fn pl_skin_backstop(after_vr: u8, skin: Option<f32>, floor: u8) -> u8 {
    match skin {
        Some(s) if s >= 43.0 => after_vr.saturating_sub(3).max(floor),
        _ => after_vr,
    }
}
pub fn curve_desired(
    prev: Curve,
    skin: Option<f32>,
    die: Option<f32>,
    vr: Option<f32>,
    gate: Option<f32>,
    hyst: f32,
) -> Curve {
    curve_desired_cfg(prev, skin, die, vr, gate, hyst, CURVE_DIE_REFLEX_C)
}
pub fn curve_desired_cfg(
    prev: Curve,
    skin: Option<f32>,
    die: Option<f32>,
    vr: Option<f32>,
    gate: Option<f32>,
    hyst: f32,
    die_reflex_c: f32,
) -> Curve {
    if die.is_some_and(|d| d >= die_reflex_c) || vr.is_some_and(|v| v >= 52.0) {
        return Curve::Cool;
    }
    let Some(skin) = skin else {
        return Curve::Cool;
    };
    let Some(gate) = gate else {
        return prev;
    };
    if skin >= gate {
        return Curve::Cool;
    }
    let release = gate - hyst.max(0.0);
    if skin <= release { Curve::Quiet } else { prev }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanPlan {
    AutoCurve(Curve),
    Manual(u8),
}
pub fn effective_fan_plan(
    fan: FanMode,
    all_temps_missing: bool,
    prev_curve: Curve,
    skin: Option<f32>,
    die: Option<f32>,
    vr: Option<f32>,
) -> FanPlan {
    if all_temps_missing {
        return FanPlan::AutoCurve(Curve::Cool);
    }
    match fan {
        FanMode::Percent(n) => FanPlan::Manual(n.clamp(1, 100)),
        FanMode::Quiet => FanPlan::AutoCurve(Curve::Quiet),
        FanMode::Cool => FanPlan::AutoCurve(Curve::Cool),
        FanMode::Auto | FanMode::Pi => FanPlan::AutoCurve(curve_desired(
            prev_curve,
            skin,
            die,
            vr,
            Some(CURVE_SKIN_GATE_C),
            CURVE_SKIN_HYST_C,
        )),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurboOutcome {
    pub allow: bool,
    pub reason: &'static str,
}
#[derive(Debug, Clone, Default)]
pub struct TurboGuard {
    latched: bool,
    recover_since: Option<u64>,
}
impl TurboGuard {
    pub fn new() -> Self {
        Self::default()
    }
    fn clear(&mut self) {
        self.latched = false;
        self.recover_since = None;
    }
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        now: u64,
        skin: Option<f32>,
        skin2: Option<f32>,
        vr: Option<f32>,
        die: Option<f32>,
        on_battery: Option<bool>,
        manual_tier: bool,
        mode_invalid: bool,
        sensor_ok: bool,
    ) -> TurboOutcome {
        if mode_invalid {
            self.clear();
            return TurboOutcome {
                allow: false,
                reason: "mode invalid",
            };
        }
        if !sensor_ok {
            self.clear();
            return TurboOutcome {
                allow: false,
                reason: "sensor missing",
            };
        }
        if !opt_temp_plausible(skin)
            || !opt_temp_plausible(skin2)
            || !opt_temp_plausible(vr)
            || !opt_temp_plausible(die)
        {
            self.clear();
            return TurboOutcome {
                allow: false,
                reason: "sensor invalid",
            };
        }
        match on_battery {
            Some(true) if !manual_tier => {
                self.clear();
                return TurboOutcome {
                    allow: false,
                    reason: "battery",
                };
            }
            None => {
                self.clear();
                return TurboOutcome {
                    allow: false,
                    reason: "battery",
                };
            }
            _ => {}
        }
        let skin_eff = match (skin, skin2) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        let die_only = skin_eff.is_none() && vr.is_none() && die.is_some();
        if !die_only && (skin_eff.is_none() || vr.is_none() || die.is_none()) {
            self.clear();
            return TurboOutcome {
                allow: false,
                reason: "sensor missing",
            };
        }
        let hard = if die_only {
            die.is_some_and(|d| d >= TURBO_DIE_DENY_C)
        } else {
            skin_eff.is_some_and(|s| s >= TURBO_SKIN_DENY_C)
                || vr.is_some_and(|v| v >= TURBO_VR_DENY_C)
                || die.is_some_and(|d| d >= TURBO_DIE_DENY_C)
        };
        if hard {
            self.latched = true;
            self.recover_since = None;
            return TurboOutcome {
                allow: false,
                reason: "thermal",
            };
        }
        if self.latched {
            let below_allow = if die_only {
                die.is_some_and(|d| d <= TURBO_DIE_ALLOW_C)
            } else {
                skin_eff.is_some_and(|s| s <= TURBO_SKIN_ALLOW_C)
                    && vr.is_some_and(|v| v <= TURBO_VR_ALLOW_C)
                    && die.is_some_and(|d| d <= TURBO_DIE_ALLOW_C)
            };
            if below_allow {
                let start = *self.recover_since.get_or_insert(now);
                if now.saturating_sub(start) >= TURBO_RECOVER_S {
                    self.latched = false;
                    self.recover_since = None;
                    return TurboOutcome {
                        allow: true,
                        reason: "ok",
                    };
                }
            } else {
                self.recover_since = None;
            }
            return TurboOutcome {
                allow: false,
                reason: "recovering",
            };
        }
        TurboOutcome {
            allow: true,
            reason: "ok",
        }
    }
}
pub fn desired_no_turbo(
    mode: TurboMode,
    effective_tier: Tier,
    on_battery: Option<bool>,
    guard_allow: bool,
) -> u8 {
    match mode {
        TurboMode::Off => 1,
        TurboMode::On => {
            if guard_allow {
                0
            } else {
                1
            }
        }
        TurboMode::Auto => {
            if on_battery == Some(false) && effective_tier != Tier::PowerSaver && guard_allow {
                0
            } else {
                1
            }
        }
    }
}

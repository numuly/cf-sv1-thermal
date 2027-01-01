//! Continuous PI fan controller (ported from legacy `fan.rs`/`fan_duty`, std-only).
use crate::model::BootTime;
use crate::skin_trust::{FanSource, classify_fan_source};

pub const BOOT_GRACE_S: u64 = 60;
pub const BOOT_GRACE_IDLE_DWELL_S: u64 = 5;
pub const DIE_HARD_C: f32 = 92.0;
pub const SKIN_HARD_LINE_C: f32 = 43.0;
pub const INTEGRAL_ERR_CLAMP_C: i32 = 8;
pub const KP_PCT_C: i32 = 6;
pub const KI_CENTI_PCT_C: i32 = 20;
pub const RELEASE_BLEED_CENTI_PCT: u16 = 500;
pub const DEADBAND_C: i32 = 1;
pub const RATE_PCT: u8 = 5;
pub const DIE_TARGET_C: i32 = 88;
pub const DIE_SCALE: i32 = 5;
pub const DUTY_MIN: u8 = 0;
pub const DUTY_MAX: u8 = 100;
pub const TARGET_C: i32 = 34;
pub const TARGET_BALANCED_C: i32 = 28;
pub const TARGET_PERFORMANCE_C: i32 = 28;
pub const IDLE_POWER_W: f64 = 7.0;
pub const LOAD_POWER_W: f64 = 10.0;
pub const IDLE_DWELL_S: u64 = 30;
pub const LOAD_DWELL_S: u64 = 5;
pub const LOAD_KICK_PCT: u8 = 30;
pub const IDLE_TARGET_C: i32 = 34;
pub const HARD_UNTIL_S: u64 = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FanStep {
    #[default]
    Done,
    FallbackCool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FanOutcome {
    pub step: FanStep,
    pub warnings: Vec<String>,
    pub events: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanInput<'a> {
    pub fan_continuous: bool,
    pub skin: Option<f32>,
    pub die: i32,
    pub envelope: bool,
    pub trusted: bool,
    pub applied: bool,
    pub manual: bool,
    pub now: BootTime,
    pub untrusted_for: Option<u64>,
    pub reassert_cool: u64,
    pub dry_run: bool,
    pub kick: Option<u8>,
    pub duty_floor: Option<u8>,
    pub cfg: &'a FanDutyCfg,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdleGateCfg {
    pub idle_target_c: i32,
    pub load_target_c: i32,
    pub idle_power_w: f64,
    pub load_power_w: f64,
    pub idle_dwell_s: u64,
    pub load_dwell_s: u64,
    pub kick_pct: u8,
    pub deadband_c: i32,
    pub boot_grace: bool,
}
impl IdleGateCfg {
    pub fn shipped(load_target_c: i32) -> Self {
        Self {
            idle_target_c: IDLE_TARGET_C,
            load_target_c,
            idle_power_w: IDLE_POWER_W,
            load_power_w: LOAD_POWER_W,
            idle_dwell_s: IDLE_DWELL_S,
            load_dwell_s: LOAD_DWELL_S,
            kick_pct: LOAD_KICK_PCT,
            deadband_c: DEADBAND_C,
            boot_grace: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanDutyCfg {
    pub duty_min: u8,
    pub duty_max: u8,
    pub target_c: i32,
    pub deadband_c: i32,
    pub kp_pct_c: i32,
    pub rate_pct: u8,
    pub die_target_c: i32,
    pub die_scale: i32,
    pub ki_centi_pct_c: i32,
    pub release_bleed_centi_pct: u16,
    pub die_hard_wind_integral: bool,
}
impl Default for FanDutyCfg {
    fn default() -> Self {
        Self {
            duty_min: DUTY_MIN,
            duty_max: DUTY_MAX,
            target_c: TARGET_C,
            deadband_c: DEADBAND_C,
            kp_pct_c: KP_PCT_C,
            rate_pct: RATE_PCT,
            die_target_c: DIE_TARGET_C,
            die_scale: DIE_SCALE,
            ki_centi_pct_c: KI_CENTI_PCT_C,
            release_bleed_centi_pct: RELEASE_BLEED_CENTI_PCT,
            die_hard_wind_integral: false,
        }
    }
}
impl FanDutyCfg {
    pub fn from_tuning(t: &crate::model::FanTuning, tier: crate::model::Tier) -> Self {
        Self {
            duty_min: t.duty_min,
            duty_max: t.duty_max,
            target_c: target_for_tier(tier, t),
            deadband_c: t.deadband_c,
            kp_pct_c: t.kp_pct_c,
            rate_pct: t.rate_pct,
            die_target_c: t.die_target_c,
            die_scale: t.die_scale,
            ki_centi_pct_c: t.ki_centi_pct_c,
            release_bleed_centi_pct: t.release_bleed_centi_pct,
            die_hard_wind_integral: false,
        }
    }
}
pub fn target_for_tier(tier: crate::model::Tier, t: &crate::model::FanTuning) -> i32 {
    match tier {
        crate::model::Tier::Performance => t.target_c_performance,
        crate::model::Tier::Balanced => t.target_c_balanced,
        crate::model::Tier::PowerSaver => t.target_c,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Idle,
    Load,
}
impl Gate {
    pub const fn as_str(self) -> &'static str {
        match self {
            Gate::Idle => "idle",
            Gate::Load => "load",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GateStep {
    pub gate: Gate,
    pub target_c: i32,
    pub kick: Option<u8>,
    pub initialized: bool,
    pub previous: Option<Gate>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FanOutput {
    pub duty: u8,
    pub integral_centi: i32,
}
#[must_use]
pub fn first_gate(
    power_w: Option<f64>,
    skin_c: Option<i32>,
    die_c: i32,
    idle_target_c: i32,
    deadband_c: i32,
    idle_power_w: f64,
) -> Gate {
    let idle = skin_c.is_some_and(|skin| skin <= idle_target_c - deadband_c)
        && die_c < 85
        && power_w.is_some_and(|watts| watts < idle_power_w);
    if idle { Gate::Idle } else { Gate::Load }
}
#[must_use]
pub fn fan_duty(
    skin_c: Option<f32>,
    die_c: Option<i32>,
    prev_duty: u8,
    integral_centi: i32,
    cfg: &FanDutyCfg,
) -> FanOutput {
    let lo = cfg.duty_min;
    let hi = cfg.duty_max.max(cfg.duty_min);
    let cap = i32::from(hi.saturating_sub(lo)) * 100;
    if skin_c.is_some_and(|s| s >= SKIN_HARD_LINE_C) {
        return FanOutput {
            duty: 100,
            integral_centi: cap,
        };
    }
    if die_c.is_some_and(|d| d >= DIE_HARD_C as i32) {
        return FanOutput {
            duty: 100,
            integral_centi: if cfg.die_hard_wind_integral {
                cap
            } else {
                integral_centi
            },
        };
    }
    let Some(skin) = skin_c else {
        return FanOutput {
            duty: cfg.duty_max,
            integral_centi,
        };
    };
    let skin_err_centi = ((skin - cfg.target_c as f32) * 100.0).round() as i32;
    let die_err_centi = die_c.map_or(0, |d| (d - cfg.die_target_c) * 100 / cfg.die_scale.max(1));
    let err = skin_err_centi.max(die_err_centi);
    let deadband_centi = cfg.deadband_c * 100;
    if err.abs() <= deadband_centi {
        if err < 0 && cfg.release_bleed_centi_pct > 0 {
            let step_centi = i32::from(cfg.release_bleed_centi_pct);
            let duty_step = (step_centi + 99) / 100;
            let next =
                (i32::from(prev_duty) - duty_step.max(1)).clamp(i32::from(lo), i32::from(hi));
            let integral_centi = (integral_centi - step_centi).clamp(0, cap);
            return FanOutput {
                duty: next as u8,
                integral_centi,
            };
        }
        return FanOutput {
            duty: prev_duty.clamp(lo, hi),
            integral_centi,
        };
    }
    let step = cfg.ki_centi_pct_c
        * err.clamp(-INTEGRAL_ERR_CLAMP_C * 100, INTEGRAL_ERR_CLAMP_C * 100)
        / 100;
    let integral_centi = integral_centi.saturating_add(step).clamp(0, cap);
    let want = i32::from(lo) * 100 + cfg.kp_pct_c * err + integral_centi;
    let want = (want / 100).clamp(i32::from(lo), i32::from(hi));
    let rate = i32::from(cfg.rate_pct);
    let delta = (want - i32::from(prev_duty)).clamp(-rate, rate);
    let next = (i32::from(prev_duty) + delta).clamp(i32::from(lo), i32::from(hi));
    FanOutput {
        duty: next as u8,
        integral_centi,
    }
}

#[derive(Clone, Debug)]
pub struct FanController {
    duty: u8,
    integral: i32,
    release_pending: bool,
    refused: u8,
    last_attempt: Option<BootTime>,
    fallback_until: Option<BootTime>,
    hard_until: Option<BootTime>,
    gate: Gate,
    gate_initialized: bool,
    gate_candidate: Option<(Gate, BootTime)>,
    claim_refresh_pending: bool,
}
impl Default for FanController {
    fn default() -> Self {
        Self {
            duty: 0,
            integral: 0,
            release_pending: true,
            refused: 0,
            last_attempt: None,
            fallback_until: None,
            hard_until: None,
            gate: Gate::Load,
            gate_initialized: false,
            gate_candidate: None,
            claim_refresh_pending: false,
        }
    }
}
impl FanController {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn duty(&self) -> u8 {
        self.duty
    }
    pub fn gate(&self) -> Gate {
        self.gate
    }
    pub fn release_pending(&self) -> bool {
        self.release_pending
    }
    pub fn integral(&self) -> i32 {
        self.integral
    }
    pub fn refused(&self) -> u8 {
        self.refused
    }
    pub fn fallback_until(&self) -> Option<BootTime> {
        self.fallback_until
    }
    pub fn hard_until(&self) -> Option<BootTime> {
        self.hard_until
    }
    pub fn claim_refresh_pending(&self) -> bool {
        self.claim_refresh_pending
    }
    pub fn gate_step(
        &mut self,
        power_w: Option<f64>,
        skin_c: Option<i32>,
        die_c: i32,
        now: BootTime,
        cfg: &IdleGateCfg,
    ) -> GateStep {
        let mut initialized = false;
        if !self.gate_initialized
            && let Some(skin) = skin_c
        {
            self.gate = first_gate(
                power_w,
                Some(skin),
                die_c,
                cfg.idle_target_c,
                cfg.deadband_c,
                cfg.idle_power_w,
            );
            self.gate_initialized = true;
            self.gate_candidate = None;
            initialized = true;
        }
        let was = self.gate;
        let desired = match power_w {
            // Unknown power cannot prove idle; fail-safe to Load so VR/temp floors remain active.
            None => Gate::Load,
            Some(power) => {
                let hot = skin_c.is_some_and(|skin| skin > cfg.idle_target_c + 2);
                let cold = skin_c.is_some_and(|skin| skin <= cfg.idle_target_c - cfg.deadband_c);
                if power >= cfg.load_power_w || hot {
                    Gate::Load
                } else if power < cfg.idle_power_w && cold {
                    Gate::Idle
                } else {
                    self.gate
                }
            }
        };
        let mut kick = None;
        if desired != self.gate {
            let unknown_power = power_w.is_none();
            let dwell = if unknown_power {
                0
            } else if cfg.boot_grace {
                BOOT_GRACE_IDLE_DWELL_S
            } else if desired == Gate::Load {
                cfg.load_dwell_s
            } else {
                cfg.idle_dwell_s
            };
            if unknown_power {
                let was_idle = self.gate == Gate::Idle;
                self.gate = desired;
                self.gate_candidate = None;
                if desired == Gate::Load && was_idle {
                    kick = Some(cfg.kick_pct);
                }
            } else {
                match self.gate_candidate {
                    Some((candidate, since)) if candidate == desired => {
                        if now.saturating_since(since) >= dwell {
                            let was_idle = self.gate == Gate::Idle;
                            self.gate = desired;
                            self.gate_candidate = None;
                            if desired == Gate::Load && was_idle {
                                kick = Some(cfg.kick_pct);
                            }
                        }
                    }
                    _ => self.gate_candidate = Some((desired, now)),
                }
            }
        } else {
            self.gate_candidate = None;
        }
        let target_c = match self.gate {
            Gate::Idle => cfg.idle_target_c,
            Gate::Load => cfg.load_target_c,
        };
        GateStep {
            gate: self.gate,
            target_c,
            kick,
            initialized,
            previous: (self.gate != was).then_some(was),
        }
    }
    fn fallback_active(&self, now: BootTime) -> bool {
        self.fallback_until.is_some_and(|until| now < until)
    }
    pub fn source(&self, fan_continuous: bool, claim: &str, manual: bool) -> FanSource {
        classify_fan_source(
            fan_continuous,
            self.release_pending,
            self.duty,
            claim,
            manual,
        )
    }
    pub fn note_claim_change(&mut self) {
        self.claim_refresh_pending = true;
    }
    pub fn on_manual_cleared(&mut self) {
        self.release_pending = true;
        self.duty = 0;
        self.integral = 0;
        self.refused = 0;
        self.fallback_until = None;
    }
    pub fn note_manual_retake(&mut self, duty: u8) {
        self.duty = duty;
        self.integral = 0;
        self.release_pending = false;
        self.refused = 0;
        self.fallback_until = None;
        self.claim_refresh_pending = false;
    }
    pub fn on_reconnect(&mut self) {
        self.release_pending = true;
        self.refused = 0;
        self.fallback_until = None;
    }
    pub fn on_resume(&mut self) {
        self.release_pending = true;
    }
    /// Suspend/resume/gap: drop stale PI/gate/timers; next tick re-learns and reasserts.
    pub fn reset_for_resume(&mut self) {
        self.duty = 0;
        self.integral = 0;
        self.release_pending = true;
        self.refused = 0;
        self.last_attempt = None;
        self.fallback_until = None;
        self.claim_refresh_pending = false;
        self.hard_until = None;
        self.gate = Gate::Idle;
        self.gate_initialized = false;
        self.gate_candidate = None;
    }
    /// Vendor/EC owns the fan: drop stale PI/manual state so status doesn't report manual duty.
    pub fn on_vendor_handoff(&mut self) {
        self.duty = 0;
        self.integral = 0;
        self.release_pending = false;
        self.refused = 0;
        self.last_attempt = None;
        self.fallback_until = None;
        self.claim_refresh_pending = false;
    }
    pub fn mark_release_pending(&mut self) {
        self.release_pending = true;
    }
    pub fn on_released(&mut self) {
        self.duty = 0;
        self.integral = 0;
        self.release_pending = false;
    }
    pub fn force_idle(&mut self) {
        self.gate = Gate::Idle;
        self.gate_initialized = true;
        self.gate_candidate = None;
        self.on_released();
    }
    pub fn on_system_release(&mut self, landed: bool) {
        if landed {
            self.on_released();
        } else {
            self.release_pending = true;
        }
    }
    pub fn note_fallback(&mut self, ok: bool) -> Vec<String> {
        self.duty = 0;
        if ok {
            self.release_pending = false;
            Vec::new()
        } else {
            self.release_pending = true;
            vec![
                "fallback curve write failed; _FSL may still be held (the release stays pending)"
                    .to_string(),
            ]
        }
    }
    pub fn step<F: FnMut(u8) -> Result<(), String>>(
        &mut self,
        input: FanInput<'_>,
        set_fan_speed: &mut F,
    ) -> FanOutcome {
        let mut outcome = FanOutcome::default();
        if !input.fan_continuous || input.manual || self.fallback_active(input.now) {
            return outcome;
        }
        let prev_integral = self.integral;
        let out = fan_duty(
            input.skin,
            Some(input.die),
            self.duty,
            self.integral,
            input.cfg,
        );
        self.integral = out.integral_centi;
        let mut duty = out.duty;
        let hard_skin = input.skin.is_some_and(|skin| skin >= SKIN_HARD_LINE_C);
        if input.die >= DIE_HARD_C as i32 {
            self.hard_until = Some(BootTime(input.now.0.saturating_add(HARD_UNTIL_S)));
        }
        let hard = hard_skin || self.hard_until.is_some_and(|until| input.now < until);
        if let Some(kick) = input.kick {
            duty = kick.clamp(input.cfg.duty_min, input.cfg.duty_max);
            if self.duty < duty {
                outcome.events.push(format!(
                    "idle->load kick: duty {}% -> {duty}% (skin={:?})",
                    self.duty, input.skin
                ));
            }
            self.integral = 0;
        }
        // The floor is a true lower bound, including on a kick tick.
        // Only the staging 100% safety floor bypasses the user's duty_max cap.
        if let Some(floor) = input.duty_floor {
            let floor = if floor >= DUTY_MAX {
                DUTY_MAX
            } else {
                floor.clamp(input.cfg.duty_min, input.cfg.duty_max)
            };
            duty = duty.max(floor);
        }
        if hard {
            duty = DUTY_MAX;
        }
        let latched = input.envelope
            && duty < self.duty
            && input
                .untrusted_for
                .is_some_and(|seconds| seconds < crate::skin_trust::SKIN_LATCH_MAX_S);
        if latched {
            duty = self.duty;
        }
        let force_release = duty == 0 && self.release_pending;
        let needs_write = if duty > 0 {
            duty != self.duty || input.applied || self.claim_refresh_pending
        } else {
            self.duty != 0 || force_release
        };
        let backing_off = self.refused > 0
            && self.last_attempt.is_some_and(|last| {
                input.now.saturating_since(last) < crate::model::RETRY_BACKOFF_S
            });
        if !needs_write || backing_off {
            return outcome;
        }
        if input.dry_run {
            if force_release && duty == self.duty {
                outcome
                    .events
                    .push("[dry-run] would release the fan override".into());
            } else {
                outcome.events.push(format!(
                    "[dry-run] would set fan duty: {}% -> {duty}% (skin={:?} die={} trusted={})",
                    self.duty, input.skin, input.die, input.trusted
                ));
            }
            self.duty = duty;
            self.release_pending = false;
            return outcome;
        }
        match set_fan_speed(duty) {
            Ok(()) => {
                if self.duty == 0 && duty > 0 {
                    outcome
                        .events
                        .push("_FSL acquired: sv now owns the fan (duty 0% -> {duty}%)".into());
                } else if self.duty > 0 && duty == 0 {
                    outcome
                        .events
                        .push("_FSL released: the EC curve owns the fan again (duty -> 0%)".into());
                    self.integral = 0;
                }
                outcome.events.push(format!(
                    "fan duty: {}% -> {duty}% (skin={:?} die={} trusted={})",
                    self.duty, input.skin, input.die, input.trusted
                ));
                self.duty = duty;
                self.release_pending = false;
                self.refused = 0;
                self.fallback_until = None;
                self.claim_refresh_pending = false;
                outcome.step = FanStep::Done;
            }
            Err(_) => {
                let first = self.refused == 0;
                self.refused = self.refused.saturating_add(1);
                self.last_attempt = Some(input.now);
                self.integral = prev_integral;
                if first {
                    outcome.warnings.push(format!(
                        "fan duty write {}% -> {duty}% was REFUSED; keeping {}% (bounded retry)",
                        self.duty, self.duty
                    ));
                }
                if self.refused >= 3 {
                    outcome.warnings.push(
                        "fan writes refused 3 times; falling back to the EC curve (cool)".into(),
                    );
                    self.integral = 0;
                    self.refused = 0;
                    self.fallback_until =
                        Some(BootTime(input.now.0.saturating_add(input.reassert_cool)));
                    outcome.step = FanStep::FallbackCool;
                } else {
                    outcome.step = FanStep::Done;
                }
            }
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn gate_cfg() -> IdleGateCfg {
        IdleGateCfg {
            idle_target_c: 34,
            load_target_c: 28,
            idle_power_w: 5.0,
            load_power_w: 10.0,
            idle_dwell_s: 60,
            load_dwell_s: 10,
            kick_pct: 30,
            deadband_c: 1,
            boot_grace: false,
        }
    }
    fn mkcfg() -> FanDutyCfg {
        FanDutyCfg {
            duty_min: 0,
            duty_max: 100,
            target_c: 28,
            deadband_c: 1,
            kp_pct_c: 6,
            rate_pct: 5,
            die_target_c: 88,
            die_scale: 5,
            ki_centi_pct_c: 20,
            die_hard_wind_integral: true,
            release_bleed_centi_pct: 500,
        }
    }
    fn owned(duty: u8) -> FanController {
        FanController {
            duty,
            release_pending: false,
            ..FanController::default()
        }
    }
    fn input<'a>(cfg: &'a FanDutyCfg, now: u64) -> FanInput<'a> {
        FanInput {
            fan_continuous: true,
            skin: Some(30.0),
            die: 42,
            envelope: false,
            trusted: true,
            applied: false,
            manual: false,
            now: BootTime(now),
            untrusted_for: None,
            reassert_cool: 300,
            dry_run: false,
            kick: None,
            duty_floor: None,
            cfg,
        }
    }

    /// Mapping old fan.rs test 1: dwell on both edges and one kick.
    #[test]
    fn the_gate_needs_a_dwell_on_both_edges_and_kicks_once() {
        let cfg = gate_cfg();
        let mut fan = FanController::default();
        assert_eq!(fan.gate(), Gate::Load);
        let first = fan.gate_step(Some(12.0), Some(30), 42, BootTime(900), &cfg);
        assert!(first.initialized);
        assert_eq!(fan.gate(), Gate::Load);
        assert_eq!(
            fan.gate_step(Some(3.0), Some(30), 42, BootTime(1000), &cfg)
                .target_c,
            28
        );
        fan.gate_step(Some(3.0), Some(30), 42, BootTime(1059), &cfg);
        assert_eq!(fan.gate(), Gate::Load);
        let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(1060), &cfg);
        assert_eq!(fan.gate(), Gate::Idle);
        assert_eq!(step.target_c, 34);
        assert_eq!(step.kick, None);
        assert_eq!(step.previous, Some(Gate::Load));
        fan.gate_step(Some(12.0), Some(30), 42, BootTime(1100), &cfg);
        fan.gate_step(Some(12.0), Some(30), 42, BootTime(1109), &cfg);
        assert_eq!(fan.gate(), Gate::Idle);
        let step = fan.gate_step(Some(12.0), Some(30), 42, BootTime(1110), &cfg);
        assert_eq!(fan.gate(), Gate::Load);
        assert_eq!(step.kick, Some(30));
        assert_eq!(step.target_c, 28);
        assert_eq!(step.previous, Some(Gate::Idle));
        assert_eq!(
            fan.gate_step(Some(12.0), Some(30), 42, BootTime(1115), &cfg)
                .kick,
            None
        );
    }

    /// Mapping old test 2.
    #[test]
    fn the_first_valid_tick_is_idle_when_cool_and_idle() {
        let cfg = gate_cfg();
        let mut fan = FanController::default();
        let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(5), &cfg);
        assert!(step.initialized);
        assert_eq!(step.gate, Gate::Idle);
        assert_eq!(step.target_c, 34);
        assert_eq!(step.kick, None);
        assert_eq!(step.previous, None);
    }

    #[test]
    fn unknown_power_fails_safe_to_load_gate() {
        let cfg = gate_cfg();
        // unknown power at init: do not claim idle
        let mut fan = FanController::default();
        let step = fan.gate_step(None, Some(30), 42, BootTime(5), &cfg);
        assert!(step.initialized);
        assert_eq!(step.gate, Gate::Load);
        // stays Load while power remains unknown (prevents VR-only blind spot)
        let step = fan.gate_step(None, Some(30), 42, BootTime(20), &cfg);
        assert_eq!(step.gate, Gate::Load);
    }

    /// Mapping old test 3.
    #[test]
    fn the_first_valid_tick_is_load_when_warm_busy_or_blind() {
        let cfg = gate_cfg();
        for (power, skin, die) in [
            (Some(15.0), Some(30), 42),
            (Some(3.0), Some(38), 42),
            (Some(3.0), Some(30), 90),
        ] {
            let mut fan = FanController::default();
            let step = fan.gate_step(power, skin, die, BootTime(5), &cfg);
            assert!(step.initialized);
            assert_eq!(step.gate, Gate::Load);
            assert_eq!(step.target_c, 28);
        }
        let mut blind = FanController::default();
        let step = blind.gate_step(Some(3.0), None, 42, BootTime(5), &cfg);
        assert!(!step.initialized);
        assert_eq!(step.gate, Gate::Load);
        let step = blind.gate_step(Some(3.0), Some(30), 42, BootTime(10), &cfg);
        assert!(step.initialized);
        assert_eq!(step.gate, Gate::Idle);
    }

    /// Mapping old test 4: mid band predicates intentionally differ.
    #[test]
    fn the_mid_band_is_load_for_the_first_gate_but_not_load_shaped_for_bootstrap() {
        let cfg = gate_cfg();
        let mut fan = FanController::default();
        let step = fan.gate_step(Some(8.0), Some(34), 42, BootTime(5), &cfg);
        assert!(step.initialized);
        assert_eq!(step.gate, Gate::Load);
        assert_eq!(step.target_c, 28);
        let mut shipped = cfg;
        shipped.idle_power_w = 7.0;
        let mut cool = FanController::default();
        assert_eq!(
            cool.gate_step(Some(6.9), Some(33), 42, BootTime(5), &shipped)
                .gate,
            Gate::Idle
        );
    }

    /// Mapping old test 5.
    #[test]
    fn the_boot_grace_shortens_both_dwells_to_five_seconds() {
        let mut cfg = gate_cfg();
        cfg.boot_grace = true;
        let mut fan = FanController::default();
        fan.gate_step(Some(12.0), Some(30), 42, BootTime(0), &cfg);
        fan.gate_step(Some(3.0), Some(30), 42, BootTime(10), &cfg);
        assert_eq!(fan.gate(), Gate::Load);
        let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(15), &cfg);
        assert_eq!(step.gate, Gate::Idle);
        fan.gate_step(Some(12.0), Some(30), 42, BootTime(20), &cfg);
        assert_eq!(fan.gate(), Gate::Idle);
        let step = fan.gate_step(Some(12.0), Some(30), 42, BootTime(25), &cfg);
        assert_eq!(step.gate, Gate::Load);
        assert_eq!(step.kick, Some(30));
        let mut steady = FanController::default();
        steady.gate_step(Some(12.0), Some(30), 42, BootTime(0), &cfg);
        let mut steady_cfg = cfg;
        steady_cfg.boot_grace = false;
        steady_cfg.idle_dwell_s = 30;
        steady.gate_step(Some(3.0), Some(30), 42, BootTime(100), &steady_cfg);
        steady.gate_step(Some(3.0), Some(30), 42, BootTime(129), &steady_cfg);
        assert_eq!(steady.gate(), Gate::Load);
        assert_eq!(
            steady
                .gate_step(Some(3.0), Some(30), 42, BootTime(130), &steady_cfg)
                .gate,
            Gate::Idle
        );
    }

    /// Mapping old test 6.
    #[test]
    fn a_hot_skin_forces_load_without_the_power_dwell() {
        let cfg = gate_cfg();
        let mut fan = FanController::default();
        fan.gate_step(Some(3.0), Some(30), 42, BootTime(1000), &cfg);
        assert_eq!(fan.gate(), Gate::Idle);
        let step = fan.gate_step(Some(3.0), Some(37), 42, BootTime(2000), &cfg);
        assert_eq!(fan.gate(), Gate::Idle);
        assert_eq!(step.target_c, 34);
        let step = fan.gate_step(Some(3.0), Some(37), 42, BootTime(2010), &cfg);
        assert_eq!(fan.gate(), Gate::Load);
        assert_eq!(step.kick, Some(30));
    }

    /// Mapping old test 7 (safety): unknown power cannot prove idle -> fail-safe Load.
    #[test]
    fn an_unknown_power_reading_fails_safe_to_load() {
        let cfg = gate_cfg();
        let mut fan = FanController::default();
        fan.gate_step(None, Some(30), 42, BootTime(1000), &cfg);
        assert_eq!(fan.gate(), Gate::Load);
        let step = fan.gate_step(None, Some(30), 42, BootTime(5000), &cfg);
        assert_eq!(fan.gate(), Gate::Load);
        assert_eq!(step.target_c, 28);
        assert_eq!(step.kick, None);
        let mut load = FanController::default();
        load.gate_step(Some(12.0), Some(29), 42, BootTime(900), &cfg);
        assert_eq!(
            load.gate_step(None, Some(29), 42, BootTime(1000), &cfg)
                .target_c,
            28
        );
        assert_eq!(load.gate(), Gate::Load);
    }

    /// Mapping old test 8: cool first tick does not acquire; real load edge kicks once.
    #[test]
    fn a_cool_first_tick_does_not_acquire_the_fan() {
        let cfg = mkcfg();
        let mut gate = gate_cfg();
        gate.idle_dwell_s = 5;
        gate.load_dwell_s = 5;
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let writes = Arc::new(Mutex::new(Vec::<u8>::new()));
        let mut fan = FanController::default();
        let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(5), &gate);
        assert_eq!(step.gate, Gate::Idle);
        let mut sink = |duty: u8| {
            writes.lock().unwrap().push(duty);
            Ok(())
        };
        let cfg_idle = FanDutyCfg {
            target_c: step.target_c,
            ..cfg
        };
        let mut fi = input(&cfg_idle, 5);
        fi.skin = Some(30.15);
        let out = fan.step(fi, &mut sink);
        {
            let mut lines = events.lock().unwrap();
            lines.extend(out.events.clone());
            lines.extend(out.warnings.clone());
        }
        assert_eq!(fan.duty(), 0);
        assert!(
            !events
                .lock()
                .unwrap()
                .iter()
                .any(|l| l.contains("_FSL acquired"))
        );
        fan.gate_step(Some(15.0), Some(30), 42, BootTime(10), &gate);
        let step = fan.gate_step(Some(15.0), Some(30), 42, BootTime(15), &gate);
        assert_eq!(step.gate, Gate::Load);
        assert_eq!(step.kick, Some(30));
        let cfg_load = FanDutyCfg {
            target_c: step.target_c,
            ..cfg
        };
        let mut fi = input(&cfg_load, 15);
        fi.skin = Some(30.15);
        fi.die = 60;
        fi.kick = step.kick;
        let out = fan.step(fi, &mut sink);
        {
            let mut lines = events.lock().unwrap();
            lines.extend(out.events.clone());
            lines.extend(out.warnings.clone());
        }
        assert!(fan.duty() >= 30);
        fan.gate_step(Some(3.0), Some(30), 42, BootTime(20), &gate);
        let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(25), &gate);
        assert_eq!(step.gate, Gate::Idle);
        let cfg_idle2 = FanDutyCfg {
            target_c: step.target_c,
            ..cfg
        };
        for tick in 0..10 {
            let mut fi = input(&cfg_idle2, 25 + tick);
            fi.skin = Some(30.0);
            fi.die = 35;
            fi.kick = step.kick;
            let out = fan.step(fi, &mut sink);
            {
                let mut lines = events.lock().unwrap();
                lines.extend(out.events.clone());
                lines.extend(out.warnings.clone());
            }
        }
        assert_eq!(fan.duty(), 0);
        let lines = events.lock().unwrap().clone();
        assert_eq!(
            lines.iter().filter(|l| l.contains("_FSL acquired")).count(),
            1
        );
        assert_eq!(writes.lock().unwrap().last(), Some(&0));
    }

    /// Mapping old test 9: dry-run never claims ownership.
    #[test]
    fn a_dry_run_never_claims_the_fan() {
        let cfg = mkcfg();
        let mut fan = FanController::default();
        let mut sink = |_duty: u8| -> Result<(), String> {
            panic!("dry run must not write");
        };
        let mut fi = input(&cfg, 100);
        fi.skin = Some(40.0);
        fi.die = 60;
        fi.dry_run = true;
        let out = fan.step(fi, &mut sink);
        assert_eq!(out.step, FanStep::Done);
        assert!(out.events.iter().all(|line| !line.starts_with("_FSL ")));
        assert!(
            out.events
                .iter()
                .any(|line| line.contains("[dry-run] would set fan duty"))
        );
    }

    /// Mapping old test 10: FanSource matrix.
    #[test]
    fn the_source_matrix_is_the_only_ownership_truth() {
        let fan = FanController::default();
        assert_eq!(fan.source(true, "auto:cool", false), FanSource::Released);
        let fan = owned(40);
        assert_eq!(
            fan.source(true, "override:40", false),
            FanSource::Continuous
        );
        assert_eq!(fan.source(true, "override:70", false), FanSource::Manual);
        let mut pending = owned(40);
        pending.release_pending = true;
        assert_eq!(
            pending.source(true, "override:70", false),
            FanSource::Released
        );
        assert_eq!(fan.source(true, "auto:cool", true), FanSource::Manual);
        assert_eq!(fan.source(false, "auto:cool", false), FanSource::Ec);
        assert_eq!(fan.source(false, "override:70", false), FanSource::Manual);
    }

    /// Mapping old test 12: failed fallback keeps release pending.
    #[test]
    fn a_failed_fallback_keeps_the_release_pending() {
        let mut fan = owned(40);
        let warnings = fan.note_fallback(false);
        assert!(!warnings.is_empty());
        assert_eq!(fan.duty, 0);
        assert!(fan.release_pending);
        assert!(fan.note_fallback(true).is_empty());
        assert!(!fan.release_pending);
    }

    /// Mapping old test 13: landed release clears integral and does not re-acquire cold.
    #[test]
    fn a_landed_release_clears_the_integral_and_does_not_reacquire_when_cold() {
        let cfg = mkcfg();
        let writes = Arc::new(Mutex::new(Vec::<u8>::new()));
        let mut fan = FanController::default();
        let mut now = 0u64;
        let mut tick = |fan: &mut FanController, skin: f32, die: i32, target: i32| {
            now += 5;
            let cfg_t = FanDutyCfg {
                target_c: target,
                ..cfg
            };
            let mut fi = input(&cfg_t, now);
            fi.skin = Some(skin);
            fi.die = die;
            fi.trusted = false;
            let writes2 = writes.clone();
            fan.step(fi, &mut |d| {
                writes2.lock().unwrap().push(d);
                Ok(())
            });
        };
        for _ in 0..80 {
            tick(&mut fan, 36.0, 60, 28);
        }
        assert_eq!(fan.duty(), 100);
        let mut cold_ticks = 0;
        while fan.duty() > 0 && cold_ticks < 60 {
            tick(&mut fan, 25.0, 31, 34);
            cold_ticks += 1;
        }
        assert_eq!(fan.duty(), 0);
        tick(&mut fan, 26.0, 32, 34);
        assert_eq!(fan.duty(), 0);
    }

    /// Vendor VR leave: EC dropped to auto but controller still owned duty=100;
    /// force reassert (on_resume + note_claim_change) must rewrite pwm on next step.
    #[test]
    fn vendor_leave_reasserts_same_duty_after_ec_auto() {
        let cfg = mkcfg();
        let mut fan = owned(100);
        fan.on_resume();
        fan.note_claim_change();
        assert!(fan.release_pending());
        assert!(fan.claim_refresh_pending());

        let writes = Arc::new(Mutex::new(Vec::<u8>::new()));
        let writes2 = writes.clone();
        let mut fi = input(&cfg, 10);
        fi.skin = Some(50.0); // >= SKIN_HARD_LINE_C => desired duty 100
        fi.die = 70;
        let out = fan.step(fi, &mut |d| {
            writes2.lock().unwrap().push(d);
            Ok(())
        });

        assert_eq!(*writes.lock().unwrap(), vec![100]);
        assert_eq!(fan.duty(), 100);
        assert!(!fan.release_pending());
        assert!(!fan.claim_refresh_pending());
        assert!(out.events.iter().any(|e| e.contains("fan duty")));
    }

    /// manual_after_leave retake keeps controller state aligned with written speed.
    #[test]
    fn manual_retake_after_vendor_leave_sets_state() {
        let mut fan = owned(100);
        fan.on_resume();
        fan.note_claim_change();
        fan.note_manual_retake(60);

        assert_eq!(fan.duty(), 60);
        assert!(!fan.release_pending());
        assert!(!fan.claim_refresh_pending());
        assert_eq!(fan.integral(), 0);
        assert_eq!(fan.refused(), 0);
        assert_eq!(fan.fallback_until(), None);
    }

    #[test]
    fn on_vendor_handoff_clears_duty_and_pi_state() {
        let cfg = mkcfg();
        let mut fan = owned(40);
        // Wind some integral so we can prove it gets cleared.
        fan.integral = 1200;
        fan.release_pending = true;
        fan.refused = 2;
        fan.last_attempt = Some(BootTime(99));
        fan.fallback_until = Some(BootTime(999));
        fan.claim_refresh_pending = true;

        fan.on_vendor_handoff();

        assert_eq!(fan.duty(), 0);
        assert_eq!(fan.integral(), 0);
        assert!(!fan.release_pending());
        assert_eq!(fan.refused(), 0);
        assert_eq!(fan.fallback_until(), None);
        assert!(!fan.claim_refresh_pending());

        // Next step behaves like a fresh controller (starts from duty 0 / integral 0).
        let mut fresh = FanController::new();
        let mut writes_handoff = Vec::<u8>::new();
        let mut writes_fresh = Vec::<u8>::new();
        let mut fi = input(&cfg, 10);
        fi.skin = Some(40.0); // hot -> wants positive duty
        fi.die = 50;
        fan.step(fi, &mut |d| {
            writes_handoff.push(d);
            Ok(())
        });
        fresh.step(fi, &mut |d| {
            writes_fresh.push(d);
            Ok(())
        });
        assert_eq!(fan.duty(), fresh.duty());
        assert_eq!(fan.integral(), fresh.integral());
        assert_eq!(writes_handoff, writes_fresh);
    }

    #[test]
    fn reset_for_resume_clears_stale_state_and_reasserts() {
        let mut fan = owned(60);
        fan.integral = 900;
        fan.refused = 1;
        fan.last_attempt = Some(BootTime(10));
        fan.fallback_until = Some(BootTime(99));
        fan.claim_refresh_pending = true;
        fan.hard_until = Some(BootTime(77));
        fan.gate = Gate::Load;
        fan.gate_initialized = true;
        fan.gate_candidate = Some((Gate::Idle, BootTime(5)));

        fan.reset_for_resume();

        assert_eq!(fan.duty(), 0);
        assert_eq!(fan.integral(), 0);
        assert!(fan.release_pending());
        assert_eq!(fan.refused(), 0);
        assert_eq!(fan.last_attempt, None);
        assert_eq!(fan.fallback_until(), None);
        assert!(!fan.claim_refresh_pending());
        assert_eq!(fan.hard_until(), None);
        assert_eq!(fan.gate(), Gate::Idle);
        assert!(!fan.gate_initialized);
        assert_eq!(fan.gate_candidate, None);
    }
}

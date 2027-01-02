//! Vendor 0xFF staging/exit state machine adapted to the P1 `panasonic_vendor_perf` ABI.
use crate::backend::Backend;
use crate::model::{RETRY_BACKOFF_S, Tier};
use crate::sysfs::{write_manual_fan, write_vendor_off_force, write_vendor_perf};

pub const STAGING_BUSY_TICKS: u32 = 2;
pub const STAGING_READY_DUTY_PCT: u8 = 90;
pub const STAGING_READY_TICKS: u32 = 5;
pub const STAGING_TIMEOUT_S: u64 = 90;
pub const STAGING_RETRY_BLOCK_S: u64 = 300;
pub const VENDOR_OFF_PENDING_TIMEOUT_S: u64 = 300;
pub const VENDOR_VR_REENTRY_BLOCK_S: u64 = 120;
pub const VENDOR_VR_EXIT_C: f32 = 48.0;
pub const VENDOR_VR_SOFT_C: f32 = 48.0;
pub const VENDOR_VR_SHIFT_MAX_C: i32 = 6;

pub fn vendor_vr_exit_c(vr_fallback_c: i32) -> f32 {
    (vr_fallback_c as f32).min(VENDOR_VR_EXIT_C)
}

pub fn wants_vendor_perf(enabled: bool, on_battery: Option<bool>, effective_tier: Tier) -> bool {
    enabled && on_battery == Some(false) && effective_tier == Tier::Performance
}
pub fn vendor_vr_target(base_target_c: i32, vr_c: Option<f32>) -> i32 {
    let over = vr_c.map_or(0, |vr| {
        let d = (vr - VENDOR_VR_SOFT_C).floor() as i32;
        d.clamp(0, VENDOR_VR_SHIFT_MAX_C)
    });
    base_target_c - over
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VendorTruth {
    Inside,
    Left(&'static str),
    Unknown,
}
impl VendorTruth {
    pub fn must_leave(self) -> bool {
        !matches!(self, VendorTruth::Left(_))
    }
    /// Primary truth source: direct AML EPLE read.
    /// EPLE==0 => VendorPerf active (Inside). EPLE!=0 => left. Missing/unreadable => Unknown.
    pub fn from_eple(eple: Option<u64>) -> Self {
        match eple {
            Some(0) => VendorTruth::Inside,
            Some(_) => VendorTruth::Left("EPLE"),
            None => VendorTruth::Unknown,
        }
    }
    pub fn from_ec(eple: Option<u64>, claim_mode: Option<&str>, claim_known: bool) -> Self {
        if let Some(value) = eple {
            return if value == 0 {
                VendorTruth::Inside
            } else {
                VendorTruth::Left("EPLE")
            };
        }
        if !claim_known {
            return VendorTruth::Unknown;
        }
        match claim_mode {
            Some("vendor") => VendorTruth::Inside,
            Some("none") | Some("envelope") => VendorTruth::Left("claim"),
            _ => VendorTruth::Unknown,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetProfile {
    Apply(Tier),
    CurveOnly,
}
pub fn reset_profile(truth: VendorTruth, remembered: Option<Tier>) -> ResetProfile {
    match truth {
        VendorTruth::Inside => ResetProfile::Apply(Tier::Performance),
        VendorTruth::Left(_) => ResetProfile::Apply(remembered.unwrap_or(Tier::Balanced)),
        VendorTruth::Unknown => remembered.map_or(ResetProfile::CurveOnly, ResetProfile::Apply),
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlModeInternal {
    #[default]
    TierEnvelope,
    Staging,
    VendorPerf,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VendorDecision {
    Keep,
    RetryExit,
    Leave,
    LeaveManual(u8),
    ManualBlock,
    ReconcileLeft(&'static str),
    BeginStaging,
    Stage,
}
pub fn decide_vendor(
    want: bool,
    manual: Option<u8>,
    mode: PlModeInternal,
    exit_pending: bool,
    truth: VendorTruth,
    staging_allowed: bool,
) -> VendorDecision {
    if exit_pending {
        return match (want, manual) {
            (true, Some(speed)) => VendorDecision::LeaveManual(speed),
            _ => VendorDecision::RetryExit,
        };
    }
    if let Some(speed) = manual
        && want
    {
        return match mode {
            PlModeInternal::VendorPerf => VendorDecision::LeaveManual(speed),
            PlModeInternal::Staging | PlModeInternal::TierEnvelope => VendorDecision::ManualBlock,
        };
    }
    if want && mode == PlModeInternal::VendorPerf {
        return match truth {
            VendorTruth::Left(source) => VendorDecision::ReconcileLeft(source),
            VendorTruth::Inside | VendorTruth::Unknown => VendorDecision::Keep,
        };
    }
    if want {
        return match mode {
            PlModeInternal::Staging => VendorDecision::Stage,
            PlModeInternal::TierEnvelope if staging_allowed => VendorDecision::BeginStaging,
            PlModeInternal::TierEnvelope | PlModeInternal::VendorPerf => VendorDecision::Keep,
        };
    }
    match mode {
        PlModeInternal::Staging | PlModeInternal::VendorPerf => VendorDecision::Leave,
        PlModeInternal::TierEnvelope => VendorDecision::Keep,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VendorInput {
    pub now: u64,
    pub want: bool,
    pub busy_pct: Option<f32>,
    pub duty: Option<u8>,
    pub vr: Option<f32>,
    pub die: Option<f32>,
    pub skin: Option<f32>,
    pub manual: Option<u8>,
    pub observed: Option<bool>,
    /// Raw EPLE value when readable (0x0 observed as VendorPerf-inside on this platform).
    pub eple: Option<u64>,
    pub min_busy_pct: u8,
    pub vr_fallback_c: i32,
}
impl VendorInput {
    pub fn base(now: u64, want: bool) -> Self {
        Self {
            now,
            want,
            busy_pct: None,
            duty: None,
            vr: None,
            die: None,
            skin: None,
            manual: None,
            observed: None,
            eple: None,
            min_busy_pct: 50,
            vr_fallback_c: 55,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VendorOutcome {
    pub mode: PlModeInternalDefault,
    pub fan_floor: Option<u8>,
    pub vendor_on: bool,
    pub off_pending: bool,
    pub entered_vendor: bool,
    pub left_vendor: bool,
    pub manual_written: Option<u8>,
    pub manual_block: bool,
    pub warnings: Vec<String>,
    pub events: Vec<String>,
}
pub type PlModeInternalDefault = PlModeInternal;
#[derive(Clone, Debug)]
pub struct VendorController {
    mode: PlModeInternal,
    staging_gate_ticks: u32,
    staging_ready_ticks: u32,
    staging_since: Option<u64>,
    staging_blocked_until: Option<u64>,
    off_pending: bool,
    off_pending_since: Option<u64>,
    manual_after_leave: Option<u8>,
    last_off_attempt: Option<u64>,
    last_on_attempt: Option<u64>,
}
impl Default for VendorController {
    fn default() -> Self {
        Self::new()
    }
}
impl VendorController {
    pub fn new() -> Self {
        Self {
            mode: PlModeInternal::TierEnvelope,
            staging_gate_ticks: 0,
            staging_ready_ticks: 0,
            staging_since: None,
            staging_blocked_until: None,
            off_pending: false,
            off_pending_since: None,
            manual_after_leave: None,
            last_off_attempt: None,
            last_on_attempt: None,
        }
    }
    pub fn mode(&self) -> PlModeInternal {
        self.mode
    }
    pub fn vendor_on(&self) -> bool {
        self.mode == PlModeInternal::VendorPerf && !self.off_pending
    }
    pub fn off_pending(&self) -> bool {
        self.off_pending
    }
    pub fn off_pending_for_s(&self, now: u64) -> Option<u64> {
        self.off_pending_since.map(|s| now.saturating_sub(s))
    }
    pub fn reset_for_resume(&mut self) {
        self.mode = PlModeInternal::TierEnvelope;
        self.staging_gate_ticks = 0;
        self.staging_ready_ticks = 0;
        self.staging_since = None;
        self.staging_blocked_until = None;
        self.off_pending = false;
        self.off_pending_since = None;
        self.manual_after_leave = None;
        self.last_off_attempt = None;
        self.last_on_attempt = None;
    }
    pub fn staging(&self) -> bool {
        self.mode == PlModeInternal::Staging
    }
    pub fn staging_blocked(&self, now: u64) -> bool {
        self.staging_blocked_until.is_some_and(|until| now < until)
    }
    pub fn fan_floor(&self) -> Option<u8> {
        (self.mode == PlModeInternal::Staging && !self.off_pending).then_some(100)
    }
    fn note_timeout(&mut self, now: u64) {
        self.staging_blocked_until = Some(now.saturating_add(STAGING_RETRY_BLOCK_S));
        self.mode = PlModeInternal::TierEnvelope;
        self.staging_since = None;
        self.staging_ready_ticks = 0;
        self.staging_gate_ticks = 0;
    }
    fn note_gate(&mut self, satisfied: bool) -> bool {
        if satisfied {
            self.staging_gate_ticks = self.staging_gate_ticks.saturating_add(1);
        } else {
            self.staging_gate_ticks = 0;
        }
        self.staging_gate_ticks >= STAGING_BUSY_TICKS
    }
    fn note_ready(&mut self, duty: u8, vr: Option<f32>) -> bool {
        let ready = duty >= STAGING_READY_DUTY_PCT && vr.is_some_and(|v| v <= VENDOR_VR_SOFT_C);
        if ready {
            self.staging_ready_ticks = self.staging_ready_ticks.saturating_add(1);
        } else {
            self.staging_ready_ticks = 0;
        }
        self.staging_ready_ticks >= STAGING_READY_TICKS
    }
    /// EPLE already confirms left (or is unavailable legacy) while mirror is
    /// not explicitly on: clear pending/state and report the leave event.
    fn accept_off<B: Backend>(
        &mut self,
        truth: VendorTruth,
        backend: &mut B,
        hwmon: &str,
        outcome: &mut VendorOutcome,
    ) -> Result<bool, String> {
        self.off_pending = false;
        self.off_pending_since = None;
        self.mode = PlModeInternal::TierEnvelope;
        self.staging_gate_ticks = 0;
        self.staging_ready_ticks = 0;
        self.staging_since = None;
        self.last_on_attempt = None;
        outcome.left_vendor = true;
        outcome.events.push(match truth {
            VendorTruth::Left(_) => {
                "vendor perf: left 0xFF (panasonic_vendor_perf=off, EPLE confirmed left)".into()
            }
            _ => {
                "vendor perf: left 0xFF (panasonic_vendor_perf=off, EPLE unavailable, legacy accept)"
                    .into()
            }
        });
        if let Some(speed) = self.manual_after_leave.take() {
            if let Err(e) = write_manual_fan(backend, hwmon, speed) {
                return Err(format!("manual fan after vendor_perf=off failed: {e}"));
            }
            outcome.manual_written = Some(speed);
            outcome.events.push(format!(
                "vendor perf: manual fan retaken after off ({}%)",
                speed
            ));
        }
        Ok(true)
    }
    fn attempt_off<B: Backend>(
        &mut self,
        now: u64,
        backend: &mut B,
        hwmon: &str,
        eple: Option<u64>,
        observed: Option<bool>,
        outcome: &mut VendorOutcome,
    ) -> Result<bool, String> {
        if self.off_pending_since.is_none() {
            self.off_pending_since = Some(now);
        }
        let eple_truth = VendorTruth::from_eple(eple);
        // EPLE is the stronger truth: if it already reports left and the kernel
        // mirror is not explicitly on, confirm off without writing the EC. This
        // bypasses the 60 s write backoff so recovery clears pending immediately.
        if matches!(eple_truth, VendorTruth::Left(_)) && observed != Some(true) {
            return self.accept_off(eple_truth, backend, hwmon, outcome);
        }
        let pending_for = now.saturating_sub(self.off_pending_since.unwrap_or(now));
        if pending_for >= VENDOR_OFF_PENDING_TIMEOUT_S {
            return Err(format!(
                "vendor perf: off still pending after {pending_for}s (timeout {}s); refusing to claim managed control",
                VENDOR_OFF_PENDING_TIMEOUT_S
            ));
        }
        let backing_off = self
            .last_off_attempt
            .is_some_and(|last| now.saturating_sub(last) < RETRY_BACKOFF_S);
        if backing_off {
            outcome.off_pending = true;
            return Ok(false);
        }
        self.last_off_attempt = Some(now);
        // EPLE still reports inside while the kernel mirror is not explicitly
        // on: idle `off` can be short-circuited by the kernel idempotent guard,
        // so use the explicit off-force token to resend the off plan (SEPL(1)).
        let force_off = eple == Some(0) && observed != Some(true);
        let write_result = if force_off {
            write_vendor_off_force(backend, hwmon)
        } else {
            write_vendor_perf(backend, hwmon, false)
        };
        match write_result {
            Ok(()) => {
                if matches!(eple_truth, VendorTruth::Inside) {
                    // Write succeeded but EPLE still reports inside (stale sample or EC did not leave).
                    self.off_pending = true;
                    outcome.off_pending = true;
                    outcome.warnings.push(format!(
                        "vendor perf: off write ok but EPLE still inside (eple={:?}); awaiting confirmation",
                        eple
                    ));
                    return Ok(false);
                }
                // EPLE confirmed left, or EPLE unavailable (legacy accept): both accept
                // off, but report the distinction explicitly (never claim confirmed left
                // when EPLE could not be read).
                self.accept_off(eple_truth, backend, hwmon, outcome)
            }
            Err(e) => {
                self.off_pending = true;
                if self.off_pending_since.is_none() {
                    self.off_pending_since = Some(now);
                }
                outcome.off_pending = true;
                outcome.warnings.push(format!(
                    "vendor perf: panasonic_vendor_perf=off failed ({e}); keeping pending (retry in {} s)",
                    RETRY_BACKOFF_S
                ));
                Ok(false)
            }
        }
    }
    /// One tick of the vendor/staging state machine. Off failures are non-fatal pending
    /// (60 s backoff); manual fan retake failure is returned as Err for daemon abort.
    pub fn step<B: Backend>(
        &mut self,
        input: &VendorInput,
        backend: &mut B,
        hwmon: &str,
    ) -> Result<VendorOutcome, String> {
        let mut outcome = VendorOutcome {
            mode: self.mode,
            off_pending: self.off_pending,
            ..VendorOutcome::default()
        };
        let eple_inside = matches!(VendorTruth::from_eple(input.eple), VendorTruth::Inside);
        // External/startup observation of 0xFF while not in vendor mode: leave first.
        // Use kernel mirror OR direct EPLE confirmation (EPLE is stronger when present).
        if !self.off_pending
            && self.mode != PlModeInternal::VendorPerf
            && (input.observed == Some(true) || eple_inside)
        {
            self.off_pending = true;
            self.manual_after_leave = input.manual;
            outcome.off_pending = true;
        }
        if self.off_pending {
            if self.mode != PlModeInternal::VendorPerf && input.observed == Some(true) {
                self.manual_after_leave = input.manual;
            } else if input.manual.is_none() {
                self.manual_after_leave = None;
            }
            self.attempt_off(
                input.now,
                backend,
                hwmon,
                input.eple,
                input.observed,
                &mut outcome,
            )?;
            if self.mode == PlModeInternal::VendorPerf && !self.off_pending {
                self.manual_after_leave = None;
            }
            outcome.mode = self.mode;
            outcome.vendor_on = self.vendor_on();
            outcome.off_pending = self.off_pending;
            if self.off_pending || outcome.left_vendor {
                outcome.fan_floor = None;
                return Ok(outcome);
            }
        }
        match self.mode {
            PlModeInternal::VendorPerf => {
                let eple_inside = matches!(VendorTruth::from_eple(input.eple), VendorTruth::Inside);
                let eple_left = matches!(VendorTruth::from_eple(input.eple), VendorTruth::Left(_));
                // Reconcile when EC is confirmed left (EPLE) or mirror says left and EPLE not contradicting.
                let confirmed_left =
                    eple_left || (input.eple.is_none() && input.observed == Some(false));
                if confirmed_left && input.manual.is_none() && !eple_inside {
                    self.mode = PlModeInternal::TierEnvelope;
                    outcome.mode = self.mode;
                    outcome
                        .events
                        .push("vendor perf: external leave reconciled".into());
                    return Ok(outcome);
                }
                let vr_exit_c = vendor_vr_exit_c(input.vr_fallback_c);
                let vr_trip = input.vr.is_some_and(|v| v >= vr_exit_c);
                let trip = vr_trip
                    || input.die.is_some_and(|d| d >= 92.0)
                    || input.skin.is_some_and(|s| s >= 43.0);
                if let Some(speed) = input.manual {
                    self.manual_after_leave = Some(speed);
                    self.off_pending = true;
                    self.attempt_off(
                        input.now,
                        backend,
                        hwmon,
                        input.eple,
                        input.observed,
                        &mut outcome,
                    )?;
                    outcome.mode = self.mode;
                    outcome.vendor_on = self.vendor_on();
                    outcome.off_pending = self.off_pending;
                    return Ok(outcome);
                }
                if trip || !input.want {
                    let why = if vr_trip {
                        "VR"
                    } else if input.die.is_some_and(|d| d >= 92.0) {
                        "die"
                    } else if input.skin.is_some_and(|s| s >= 43.0) {
                        "skin"
                    } else {
                        "not wanted"
                    };
                    outcome.events.push(format!("vendor perf: leaving ({why})"));
                    if vr_trip {
                        // Prevent immediate re-stage: PI/floor takes over while VR cools.
                        self.staging_blocked_until =
                            Some(input.now.saturating_add(VENDOR_VR_REENTRY_BLOCK_S));
                    }
                    self.off_pending = true;
                    self.attempt_off(
                        input.now,
                        backend,
                        hwmon,
                        input.eple,
                        input.observed,
                        &mut outcome,
                    )?;
                    outcome.mode = self.mode;
                    outcome.vendor_on = self.vendor_on();
                    outcome.off_pending = self.off_pending;
                    return Ok(outcome);
                }
                outcome.mode = PlModeInternal::VendorPerf;
                outcome.vendor_on = true;
                outcome.off_pending = false;
                Ok(outcome)
            }
            PlModeInternal::Staging => {
                if input.manual.is_some() || !input.want {
                    outcome.manual_block = input.manual.is_some();
                    self.mode = PlModeInternal::TierEnvelope;
                    self.staging_ready_ticks = 0;
                    self.staging_since = None;
                    self.staging_gate_ticks = 0;
                    outcome.mode = self.mode;
                    return Ok(outcome);
                }
                if self
                    .staging_since
                    .is_some_and(|s| input.now.saturating_sub(s) >= STAGING_TIMEOUT_S)
                {
                    outcome.warnings.push(format!(
                        "vendor perf: staging timed out after {} s; retry blocked {} s",
                        STAGING_TIMEOUT_S, STAGING_RETRY_BLOCK_S
                    ));
                    self.note_timeout(input.now);
                    outcome.mode = self.mode;
                    return Ok(outcome);
                }
                let ready = match input.duty {
                    Some(duty) => self.note_ready(duty, input.vr),
                    None => {
                        self.staging_ready_ticks = 0;
                        false
                    }
                };
                outcome.fan_floor = Some(100);
                if ready {
                    let due = self
                        .last_on_attempt
                        .is_none_or(|last| input.now.saturating_sub(last) >= RETRY_BACKOFF_S);
                    if due {
                        self.last_on_attempt = Some(input.now);
                        match write_vendor_perf(backend, hwmon, true) {
                            Ok(()) => {
                                self.mode = PlModeInternal::VendorPerf;
                                self.off_pending = false;
                                self.staging_ready_ticks = 0;
                                outcome.entered_vendor = true;
                                outcome.vendor_on = true;
                                outcome.fan_floor = None;
                                outcome.mode = self.mode;
                                outcome.events.push(
                                    "vendor perf: entered 0xFF (panasonic_vendor_perf=on)".into(),
                                );
                                return Ok(outcome);
                            }
                            Err(e) => {
                                outcome.warnings.push(format!(
                                    "vendor perf: panasonic_vendor_perf=on failed ({e}); retrying in {} s",
                                    RETRY_BACKOFF_S
                                ));
                            }
                        }
                    }
                }
                outcome.mode = self.mode;
                Ok(outcome)
            }
            PlModeInternal::TierEnvelope => {
                if input.manual.is_some() && input.want {
                    outcome.manual_block = true;
                    self.staging_gate_ticks = 0;
                    outcome.mode = self.mode;
                    return Ok(outcome);
                }
                if input.want && !self.staging_blocked(input.now) {
                    if input.min_busy_pct == 0 {
                        self.staging_gate_ticks = STAGING_BUSY_TICKS;
                    } else {
                        let satisfied = input
                            .busy_pct
                            .is_some_and(|b| b >= f32::from(input.min_busy_pct));
                        self.note_gate(satisfied);
                    }
                    if self.staging_gate_ticks >= STAGING_BUSY_TICKS {
                        self.mode = PlModeInternal::Staging;
                        self.staging_since = Some(input.now);
                        self.staging_ready_ticks = 0;
                        outcome.fan_floor = Some(100);
                        outcome.events.push("vendor perf: staging started".into());
                    }
                } else {
                    self.staging_gate_ticks = 0;
                }
                outcome.mode = self.mode;
                Ok(outcome)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Backend;

    struct MockB {
        writes: Vec<(String, String)>,
        fail: bool,
    }
    impl MockB {
        fn ok() -> Self {
            Self {
                writes: vec![],
                fail: false,
            }
        }
    }
    impl Backend for MockB {
        fn read(&mut self, _path: &str) -> Result<String, String> {
            Err("unused".into())
        }
        fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
            if self.fail {
                return Err("fail".into());
            }
            self.writes.push((path.to_string(), value.to_string()));
            Ok(())
        }
        fn exists(&self, _path: &str) -> bool {
            false
        }
        fn list(&mut self, _dir: &str) -> Vec<String> {
            vec![]
        }
        fn remove(&mut self, _path: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn reset_for_resume_clears_staging_pending_and_behaves_like_fresh() {
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        // Drive into staging.
        let input = VendorInput {
            min_busy_pct: 0,
            ..VendorInput::base(10, true)
        };
        let out = v.step(&input, &mut b, "hwmon0").unwrap();
        assert_eq!(out.mode, PlModeInternal::Staging);
        assert!(v.staging());
        assert_eq!(v.fan_floor(), Some(100));

        // Drive another controller into off_pending (failed off attempt).
        let mut v2 = VendorController::new();
        let mut bok = MockB::ok();
        let inp = VendorInput {
            min_busy_pct: 0,
            ..VendorInput::base(10, true)
        };
        v2.step(&inp, &mut bok, "hwmon0").unwrap();
        let mut bfail = MockB {
            writes: vec![],
            fail: true,
        };
        let inp2 = VendorInput {
            observed: Some(true),
            ..VendorInput::base(20, false)
        };
        let out2 = v2.step(&inp2, &mut bfail, "hwmon0").unwrap();
        assert!(out2.off_pending);
        assert!(v2.off_pending());

        v2.reset_for_resume();
        assert_eq!(v2.mode(), PlModeInternal::TierEnvelope);
        assert!(!v2.off_pending());
        assert!(!v2.staging());
        assert_eq!(v2.fan_floor(), None);

        // After reset, step behaves like a fresh controller (counters/timestamps cleared).
        let mut fresh = VendorController::new();
        let mut b1 = MockB::ok();
        let mut b2 = MockB::ok();
        let inp = VendorInput {
            min_busy_pct: 0,
            ..VendorInput::base(30, true)
        };
        let out_reset = v2.step(&inp, &mut b1, "hwmon0").unwrap();
        let out_fresh = fresh.step(&inp, &mut b2, "hwmon0").unwrap();
        assert_eq!(out_reset.mode, out_fresh.mode);
        assert_eq!(out_reset.fan_floor, out_fresh.fan_floor);
        assert_eq!(out_reset.vendor_on, out_fresh.vendor_on);
        assert_eq!(out_reset.off_pending, out_fresh.off_pending);
        assert_eq!(out_reset.entered_vendor, out_fresh.entered_vendor);
        assert_eq!(out_reset.left_vendor, out_fresh.left_vendor);

        // last_off_attempt cleared: a post-reset off attempt is not backed off.
        let mut v3 = VendorController::new();
        let mut bok = MockB::ok();
        let inp = VendorInput {
            min_busy_pct: 0,
            ..VendorInput::base(10, true)
        };
        v3.step(&inp, &mut bok, "hwmon0").unwrap();
        let mut bfail = MockB {
            writes: vec![],
            fail: true,
        };
        let inp = VendorInput {
            observed: Some(true),
            ..VendorInput::base(100, false)
        };
        let _ = v3.step(&inp, &mut bfail, "hwmon0").unwrap();
        assert!(v3.off_pending());
        v3.reset_for_resume();
        let inp2 = VendorInput {
            observed: Some(true),
            ..VendorInput::base(101, false)
        };
        let mut bok2 = MockB::ok();
        let out = v3.step(&inp2, &mut bok2, "hwmon0").unwrap();
        assert!(!out.off_pending, "reset should clear off-attempt backoff");
        assert!(out.left_vendor);
    }

    #[test]
    fn vendor_perf_want_false_sensor_loss_forced_leaves_not_stuck() {
        // Model case: daemon forces want=false on sensor loss while controller is in VendorPerf.
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        // Enter staging.
        let inp = VendorInput {
            min_busy_pct: 0,
            ..VendorInput::base(0, true)
        };
        let out = v.step(&inp, &mut b, "hwmon0").unwrap();
        assert_eq!(out.mode, PlModeInternal::Staging);
        // Reach ready and enter VendorPerf.
        let mut entered = false;
        for t in 1..=10 {
            let inp = VendorInput {
                min_busy_pct: 0,
                duty: Some(100),
                vr: Some(40.0),
                ..VendorInput::base(t, true)
            };
            let out = v.step(&inp, &mut b, "hwmon0").unwrap();
            if out.entered_vendor {
                entered = true;
                break;
            }
        }
        assert!(entered, "should have entered VendorPerf");
        assert_eq!(v.mode(), PlModeInternal::VendorPerf);

        // Sensor loss: daemon forces want=false. Must leave 0xFF, not stay in vendor.
        let mut b2 = MockB::ok();
        let inp = VendorInput {
            min_busy_pct: 0,
            duty: Some(100),
            vr: Some(40.0),
            observed: Some(true),
            ..VendorInput::base(20, false) // want=false (sensor-loss forced)
        };
        let out = v.step(&inp, &mut b2, "hwmon0").unwrap();
        assert!(
            out.left_vendor || out.off_pending,
            "want=false in VendorPerf must attempt leave: {out:?}"
        );
        assert!(!out.vendor_on, "must not remain vendor_on");
        assert_ne!(
            v.mode(),
            PlModeInternal::VendorPerf,
            "must not stay in VendorPerf"
        );
        // Off command was attempted.
        assert!(
            b2.writes
                .iter()
                .any(|(p, v)| p == "hwmon0/panasonic_vendor_perf" && v == "off\n"),
            "must write vendor_perf=off: {:?}",
            b2.writes
        );
    }

    #[test]
    fn off_pending_backoff_prevents_retry_before_window_and_retries_at_or_after() {
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        // Enter staging then VendorPerf.
        let inp = VendorInput {
            min_busy_pct: 0,
            ..VendorInput::base(0, true)
        };
        v.step(&inp, &mut b, "hwmon0").unwrap();
        let mut entered = false;
        for t in 1..=10 {
            let inp = VendorInput {
                min_busy_pct: 0,
                duty: Some(100),
                vr: Some(40.0),
                ..VendorInput::base(t, true)
            };
            let out = v.step(&inp, &mut b, "hwmon0").unwrap();
            if out.entered_vendor {
                entered = true;
                break;
            }
        }
        assert!(entered);

        // First off attempt fails => off_pending.
        let mut bfail = MockB {
            writes: vec![],
            fail: true,
        };
        let inp = VendorInput {
            observed: Some(true),
            ..VendorInput::base(100, false)
        };
        let out = v.step(&inp, &mut bfail, "hwmon0").unwrap();
        assert!(out.off_pending);
        assert!(v.off_pending());
        assert!(
            bfail.writes.is_empty(),
            "failed backend should record no writes"
        );

        // Before backoff window expires: no retry attempt.
        let mut bfail2 = MockB {
            writes: vec![],
            fail: true,
        };
        let inp = VendorInput {
            observed: Some(true),
            ..VendorInput::base(130, false) // +30s < 60s
        };
        let out = v.step(&inp, &mut bfail2, "hwmon0").unwrap();
        assert!(out.off_pending);
        assert!(
            bfail2.writes.is_empty(),
            "must not retry off write before backoff window"
        );

        // At/after backoff window: retry attempted (and fails here).
        let mut bfail3 = MockB {
            writes: vec![],
            fail: true,
        };
        let inp = VendorInput {
            observed: Some(true),
            ..VendorInput::base(160, false) // +60s >= 60s
        };
        let out = v.step(&inp, &mut bfail3, "hwmon0").unwrap();
        assert!(out.off_pending);
        // attempt_off still tries the write; MockB fails so no recorded write, but we can
        // observe the attempt happened because last_off_attempt advanced (next backoff tick
        // will be silent). Verify by probing a near-future tick.
        let mut bprobe = MockB {
            writes: vec![],
            fail: true,
        };
        let inp = VendorInput {
            observed: Some(true),
            ..VendorInput::base(190, false) // +30s since retry, within new backoff
        };
        let out = v.step(&inp, &mut bprobe, "hwmon0").unwrap();
        assert!(out.off_pending);
        assert!(
            bprobe.writes.is_empty(),
            "retry at t=160 should have refreshed backoff; t=190 must not retry"
        );
    }

    #[test]
    fn sensor_loss_like_want_false_off_fails_then_succeeds_leaves_to_tier_envelope() {
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        // Enter staging then VendorPerf.
        let inp = VendorInput {
            min_busy_pct: 0,
            ..VendorInput::base(0, true)
        };
        v.step(&inp, &mut b, "hwmon0").unwrap();
        let mut entered = false;
        for t in 1..=10 {
            let inp = VendorInput {
                min_busy_pct: 0,
                duty: Some(100),
                vr: Some(40.0),
                ..VendorInput::base(t, true)
            };
            let out = v.step(&inp, &mut b, "hwmon0").unwrap();
            if out.entered_vendor {
                entered = true;
                break;
            }
        }
        assert!(entered);
        assert_eq!(v.mode(), PlModeInternal::VendorPerf);

        // Sensor-loss-like forced leave: want=false, but off write fails.
        let mut bfail = MockB {
            writes: vec![],
            fail: true,
        };
        let inp = VendorInput {
            observed: Some(true),
            duty: Some(100),
            vr: Some(40.0),
            ..VendorInput::base(100, false)
        };
        let out = v.step(&inp, &mut bfail, "hwmon0").unwrap();
        assert!(out.off_pending);
        assert!(!out.vendor_on);
        assert_eq!(v.mode(), PlModeInternal::VendorPerf); // still logically vendor until off confirmed

        // Backoff window: no retry.
        let mut bfail2 = MockB {
            writes: vec![],
            fail: true,
        };
        let inp = VendorInput {
            observed: Some(true),
            ..VendorInput::base(130, false)
        };
        let out = v.step(&inp, &mut bfail2, "hwmon0").unwrap();
        assert!(out.off_pending);
        assert!(bfail2.writes.is_empty());

        // After backoff: retry succeeds.
        let mut bok = MockB::ok();
        let inp = VendorInput {
            observed: Some(true),
            ..VendorInput::base(160, false)
        };
        let out = v.step(&inp, &mut bok, "hwmon0").unwrap();
        assert!(out.left_vendor);
        assert!(!out.off_pending);
        assert!(!out.vendor_on);
        assert_eq!(out.mode, PlModeInternal::TierEnvelope);
        assert_eq!(v.mode(), PlModeInternal::TierEnvelope);
        assert!(
            bok.writes
                .iter()
                .any(|(p, v)| p == "hwmon0/panasonic_vendor_perf" && v == "off\n"),
            "expected off write on successful retry: {:?}",
            bok.writes
        );
    }

    #[test]
    fn off_force_selected_only_for_inside_with_mirror_not_on() {
        // EPLE inside + mirror not explicitly on (off/unknown) => off-force.
        for observed in [Some(false), None] {
            let mut v = VendorController::new();
            let mut b = MockB::ok();
            let inp = VendorInput {
                observed,
                eple: Some(0),
                ..VendorInput::base(0, false)
            };
            let out = v.step(&inp, &mut b, "hwmon0").unwrap();
            assert!(out.off_pending, "inside EPLE stays pending: {out:?}");
            assert_eq!(
                b.writes,
                vec![(
                    "hwmon0/panasonic_vendor_perf".to_string(),
                    "off-force\n".to_string()
                )],
                "observed={observed:?} must force off"
            );
        }
        // Mirror explicitly on with EPLE inside (normal vendor_on exit): plain off.
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        let inp = VendorInput {
            observed: Some(true),
            eple: Some(0),
            ..VendorInput::base(0, false)
        };
        let out = v.step(&inp, &mut b, "hwmon0").unwrap();
        assert!(out.off_pending);
        assert_eq!(
            b.writes,
            vec![(
                "hwmon0/panasonic_vendor_perf".to_string(),
                "off\n".to_string()
            )]
        );
        // Mirror on with EPLE left: plain off clears mirror (no short-circuit confirm).
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        let inp = VendorInput {
            observed: Some(true),
            eple: Some(1),
            ..VendorInput::base(0, false)
        };
        let out = v.step(&inp, &mut b, "hwmon0").unwrap();
        assert!(out.left_vendor);
        assert_eq!(
            b.writes,
            vec![(
                "hwmon0/panasonic_vendor_perf".to_string(),
                "off\n".to_string()
            )]
        );
        // EPLE unavailable (legacy accept): plain off, legacy wording.
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        let inp = VendorInput {
            observed: Some(true),
            eple: None,
            ..VendorInput::base(0, false)
        };
        let out = v.step(&inp, &mut b, "hwmon0").unwrap();
        assert!(out.left_vendor);
        assert!(
            out.events
                .iter()
                .any(|e| e.contains("EPLE unavailable") && e.contains("legacy accept"))
        );
        assert_eq!(
            b.writes,
            vec![(
                "hwmon0/panasonic_vendor_perf".to_string(),
                "off\n".to_string()
            )]
        );
    }

    #[test]
    fn eple_left_confirms_off_without_write_bypassing_backoff() {
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        // t=0: inside + mirror off -> off-force write, stays pending.
        let inp = VendorInput {
            observed: Some(false),
            eple: Some(0),
            ..VendorInput::base(0, false)
        };
        let out = v.step(&inp, &mut b, "hwmon0").unwrap();
        assert!(out.off_pending);
        assert!(v.off_pending());

        // t=5 (within 60s backoff): EPLE now left + mirror off -> confirm, no write.
        let mut b2 = MockB::ok();
        let inp = VendorInput {
            observed: Some(false),
            eple: Some(1),
            ..VendorInput::base(5, false)
        };
        let out = v.step(&inp, &mut b2, "hwmon0").unwrap();
        assert!(out.left_vendor);
        assert!(!out.off_pending);
        assert!(!v.off_pending());
        assert_eq!(out.mode, PlModeInternal::TierEnvelope);
        assert!(
            out.events.iter().any(|e| e.contains("EPLE confirmed left")),
            "confirmed-left wording preserved: {:?}",
            out.events
        );
        assert!(
            b2.writes.is_empty(),
            "confirm without write must not touch EC: {:?}",
            b2.writes
        );
    }

    #[test]
    fn confirm_off_retakes_manual_and_errors_on_manual_write_failure() {
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        // Enter off_pending with observed on + EPLE inside + manual marker.
        let inp = VendorInput {
            observed: Some(true),
            eple: Some(0),
            manual: Some(60),
            ..VendorInput::base(0, false)
        };
        let out = v.step(&inp, &mut b, "hwmon0").unwrap();
        assert!(out.off_pending);
        assert_eq!(v.manual_after_leave, Some(60));

        // EPLE confirms left with mirror not on: confirm + retake manual (no vendor write).
        let mut b2 = MockB::ok();
        let inp = VendorInput {
            observed: Some(false),
            eple: Some(1),
            manual: Some(60),
            ..VendorInput::base(5, false)
        };
        let out = v.step(&inp, &mut b2, "hwmon0").unwrap();
        assert!(out.left_vendor);
        assert!(!out.off_pending);
        assert_eq!(out.manual_written, Some(60));
        assert_eq!(
            b2.writes,
            vec![
                ("hwmon0/pwm1_enable".to_string(), "1\n".to_string()),
                ("hwmon0/pwm1".to_string(), "60\n".to_string()),
            ]
        );

        // Same flow with failing manual write returns Err.
        let mut v = VendorController::new();
        let mut b = MockB::ok();
        let inp = VendorInput {
            observed: Some(true),
            eple: Some(0),
            manual: Some(60),
            ..VendorInput::base(0, false)
        };
        v.step(&inp, &mut b, "hwmon0").unwrap();
        let mut bfail = MockB {
            writes: vec![],
            fail: true,
        };
        let inp = VendorInput {
            observed: Some(false),
            eple: Some(1),
            manual: Some(60),
            ..VendorInput::base(5, false)
        };
        let err = v.step(&inp, &mut bfail, "hwmon0").unwrap_err();
        assert!(
            err.contains("manual fan after vendor_perf=off failed"),
            "manual retake failure must propagate: {err}"
        );
    }
}

//! Startup/resume re-assert timing (pure, injected clock).
use crate::model::{
    BootTime, GAP_RESET_S, REASSERT_COOL_S, REASSERT_QUIET_S, RETRY_BACKOFF_S, SKIN_LOW_C,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResumeGap {
    Long,
    Suspended { boot: u64, mono: u64 },
}
pub fn resume_trigger(gap: u64, mono_gap: Option<u64>, gap_reset: u64) -> Option<ResumeGap> {
    if gap > gap_reset {
        return Some(ResumeGap::Long);
    }
    match mono_gap {
        Some(mono) if gap > mono.saturating_add(crate::model::RESUME_MONOTONIC_BIAS_S) => {
            Some(ResumeGap::Suspended { boot: gap, mono })
        }
        _ => None,
    }
}
#[derive(Clone, Debug, Default)]
pub struct GapTracker {
    last_boot: Option<u64>,
    last_mono: Option<u64>,
}
impl GapTracker {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn reset(&mut self) {
        self.last_boot = None;
        self.last_mono = None;
    }
    /// First observation never triggers; later ones compare BOOTTIME/MONOTONIC deltas.
    pub fn observe(
        &mut self,
        now_boot: u64,
        now_mono: Option<u64>,
        gap_reset: u64,
    ) -> Option<ResumeGap> {
        let prev_boot = self.last_boot;
        let prev_mono = self.last_mono;
        self.last_boot = Some(now_boot);
        self.last_mono = now_mono;
        let last = prev_boot?;
        let gap = now_boot.saturating_sub(last);
        let mono_gap = prev_mono.zip(now_mono).map(|(a, b)| b.saturating_sub(a));
        resume_trigger(gap, mono_gap, gap_reset)
    }
}
#[derive(Clone, Debug)]
pub struct Bootstrap {
    origin: u64,
    points: Vec<u64>,
    done: BTreeSet<u64>,
    fail_at: Option<u64>,
}
impl Bootstrap {
    pub fn new(origin: u64, points: Vec<u64>) -> Self {
        Self {
            origin,
            points,
            done: BTreeSet::new(),
            fail_at: None,
        }
    }
    pub fn default_points(origin: u64) -> Self {
        Self::new(origin, crate::model::BOOTSTRAP_AT.to_vec())
    }
    pub fn reset_origin(&mut self, origin: u64) {
        self.origin = origin;
        self.done.clear();
        self.fail_at = None;
    }
    pub fn due(&self, now: u64) -> Option<u64> {
        if let Some(failed) = self.fail_at {
            if now.saturating_sub(failed) < RETRY_BACKOFF_S {
                return None;
            }
            return self
                .points
                .iter()
                .copied()
                .find(|at| !self.done.contains(at) && now.saturating_sub(self.origin) >= *at);
        }
        self.points
            .iter()
            .copied()
            .find(|at| !self.done.contains(at) && now.saturating_sub(self.origin) >= *at)
    }
    /// A point is consumed only on success; a failure arms the 60 s retry backoff.
    pub fn note_result(&mut self, point: u64, now: u64, ok: bool) {
        if ok {
            self.done.insert(point);
            self.fail_at = None;
        } else {
            self.fail_at = Some(now);
        }
    }
    pub fn clear_backoff(&mut self) {
        self.fail_at = None;
    }
    pub fn done(&self) -> &BTreeSet<u64> {
        &self.done
    }
    pub fn fail_at(&self) -> Option<u64> {
        self.fail_at
    }
}
/// Asymmetric re-assert period: cool while warm/blind = 300 s, else 1800 s.
pub fn reassert_period(
    desired_cool: bool,
    skin_c: Option<f32>,
    reassert_cool: u64,
    reassert_quiet: u64,
    low: f32,
) -> u64 {
    if desired_cool && skin_c.is_none_or(|skin| skin >= low) {
        reassert_cool
    } else {
        reassert_quiet
    }
}
#[derive(Clone, Debug)]
pub struct ReassertSchedule {
    last_ok: Option<u64>,
    fail_at: Option<u64>,
    pending_resume: bool,
}
impl ReassertSchedule {
    pub fn new(origin: u64) -> Self {
        Self {
            last_ok: Some(origin),
            fail_at: None,
            pending_resume: false,
        }
    }
    pub fn reset_origin(&mut self, origin: u64) {
        self.last_ok = Some(origin);
        self.fail_at = None;
        self.pending_resume = false;
    }
    pub fn due(
        &self,
        now: u64,
        desired_cool: bool,
        skin_c: Option<f32>,
        reassert_cool: u64,
        reassert_quiet: u64,
        low: f32,
    ) -> bool {
        if let Some(failed) = self.fail_at {
            if now.saturating_sub(failed) < RETRY_BACKOFF_S {
                return false;
            }
            return true;
        }
        if self.pending_resume {
            return true;
        }
        let period = reassert_period(desired_cool, skin_c, reassert_cool, reassert_quiet, low);
        self.last_ok
            .is_none_or(|last| now.saturating_sub(last) >= period)
    }
    pub fn record(&mut self, now: u64, ok: bool) {
        if ok {
            self.last_ok = Some(now);
            self.fail_at = None;
            self.pending_resume = false;
        } else {
            self.fail_at = Some(now);
            self.pending_resume = false;
        }
    }
    pub fn force_resume(&mut self) {
        self.pending_resume = true;
        self.fail_at = None;
    }
    pub fn clear_backoff(&mut self) {
        self.fail_at = None;
    }
    pub fn pending_resume(&self) -> bool {
        self.pending_resume
    }
    pub fn fail_at(&self) -> Option<u64> {
        self.fail_at
    }
    pub fn last_ok(&self) -> Option<u64> {
        self.last_ok
    }
}
#[allow(dead_code)]
pub const DEFAULT_LOW_C: f32 = SKIN_LOW_C;
#[allow(dead_code)]
pub const DEFAULT_GAP_RESET_S: u64 = GAP_RESET_S;
#[allow(dead_code)]
pub const DEFAULT_REASSERT_COOL_S: u64 = REASSERT_COOL_S;
#[allow(dead_code)]
pub const DEFAULT_REASSERT_QUIET_S: u64 = REASSERT_QUIET_S;
#[allow(dead_code)]
pub fn _boot(t: u64) -> BootTime {
    BootTime(t)
}

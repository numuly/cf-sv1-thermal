//! EPP/no_turbo pure mapping, AC edge defaults and cpuN EPP node writes.
use crate::backend::Backend;
use crate::intent::{ControlMode, PolicySource};
use crate::model::{Tier, TierIntent, TurboMode};

pub const CPU_ROOT: &str = "/sys/devices/system/cpu";
pub const EPP_REL: &str = "cpufreq/energy_performance_preference";
pub const EPP_PERFORMANCE: &str = "performance";
pub const EPP_BALANCE: &str = "balance_performance";
pub const EPP_POWER: &str = "power";
pub const AC_EDGE_WARN: &str = "AC edge defaults not written (retrying)";

/// `(no_turbo, epp)` for the effective tier / AC state / turbo policy.
pub fn epp_for(
    control: ControlMode,
    tier: Tier,
    on_ac: bool,
    turbo: TurboMode,
) -> (u8, &'static str) {
    epp_for_tier_choice(control, tier, on_ac, turbo, false)
}
pub fn epp_for_tier_choice(
    control: ControlMode,
    tier: Tier,
    on_ac: bool,
    turbo: TurboMode,
    manual_tier: bool,
) -> (u8, &'static str) {
    match control {
        ControlMode::System => {
            let no_turbo = match turbo {
                TurboMode::Off => 1,
                TurboMode::On | TurboMode::Auto if on_ac => 0,
                TurboMode::On | TurboMode::Auto => 1,
            };
            (no_turbo, EPP_BALANCE)
        }
        ControlMode::Sv if !on_ac => {
            let no_turbo = if manual_tier && turbo == TurboMode::On {
                0
            } else {
                1
            };
            (no_turbo, EPP_POWER)
        }
        ControlMode::Sv => {
            let epp = match tier {
                Tier::Performance => EPP_PERFORMANCE,
                Tier::PowerSaver => EPP_POWER,
                Tier::Balanced => EPP_BALANCE,
            };
            let no_turbo = match turbo {
                TurboMode::On => 0,
                TurboMode::Off => 1,
                TurboMode::Auto => u8::from(tier == Tier::PowerSaver),
            };
            (no_turbo, epp)
        }
    }
}
/// The ONE expected-lever algorithm for the policy layer.
#[allow(clippy::too_many_arguments)]
pub fn desired_lever(
    control: ControlMode,
    control_source: PolicySource,
    intent: TierIntent,
    tier: Tier,
    on_ac: bool,
    turbo: TurboMode,
    turbo_source: PolicySource,
) -> (u8, &'static str) {
    if control_source == PolicySource::Invalid {
        return (1, EPP_BALANCE);
    }
    let turbo = if turbo_source == PolicySource::Invalid {
        TurboMode::Off
    } else if control == ControlMode::Sv && intent == TierIntent::Auto {
        TurboMode::Auto
    } else {
        turbo
    };
    let manual_tier = intent != TierIntent::Auto;
    epp_for_tier_choice(control, tier, on_ac, turbo, manual_tier)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeverCheck {
    pub desired_no_turbo: u8,
    pub desired_epp: &'static str,
    pub dirty: Option<&'static str>,
}
pub fn lever_check(
    control: ControlMode,
    desired: (u8, &'static str),
    actual_no_turbo: Option<u8>,
    actual_epp: Option<&str>,
) -> LeverCheck {
    let (no_turbo, epp) = desired;
    let dirty = if actual_no_turbo != Some(no_turbo) {
        Some("no_turbo")
    } else if control == ControlMode::Sv && actual_epp.is_none_or(|actual| actual != epp) {
        Some("epp")
    } else {
        None
    };
    LeverCheck {
        desired_no_turbo: no_turbo,
        desired_epp: epp,
        dirty,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcEdgeWrite {
    pub tier: &'static str,
    pub turbo: &'static str,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingEdge {
    intent_name: String,
    tier: &'static str,
    turbo: &'static str,
}
#[derive(Clone, Debug, Default)]
pub struct AcEdgeState {
    prev_battery: Option<bool>,
    pending: Option<PendingEdge>,
    warn_at: Option<u64>,
    fail_at: Option<u64>,
}
impl AcEdgeState {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn reset(&mut self) {
        self.prev_battery = None;
        self.pending = None;
        self.warn_at = None;
        self.fail_at = None;
    }
    /// Detect one AC edge and return the pending default write (if any). A returned
    /// write stays pending until `note_result(true)`; failed writes retry after 60 s.
    pub fn step(
        &mut self,
        now: u64,
        battery_now: Option<bool>,
        control: ControlMode,
        manual_intent: Option<&str>,
    ) -> Option<AcEdgeWrite> {
        let previous = self.prev_battery;
        self.prev_battery = battery_now;
        if let (Some(battery), Some(was)) = (battery_now, previous) {
            if battery != was && control == ControlMode::Sv {
                if let Some(intent) = manual_intent {
                    let (tier, turbo) = if battery {
                        ("power-saver", "off")
                    } else {
                        ("balanced", "on")
                    };
                    self.pending = Some(PendingEdge {
                        intent_name: intent.to_owned(),
                        tier,
                        turbo,
                    });
                    self.warn_at = None;
                    self.fail_at = None;
                }
            }
        }
        let pending = self.pending.clone()?;
        // A successful tier write already flips the intent to the pending target, so both the
        // original intent and the pending target mean "still ours"; any other tier is a user change.
        let still_manual = manual_intent == Some(pending.intent_name.as_str())
            || manual_intent == Some(pending.tier);
        if control != ControlMode::Sv || !still_manual {
            self.pending = None;
            self.warn_at = None;
            self.fail_at = None;
            return None;
        }
        if self
            .fail_at
            .is_some_and(|failed| now.saturating_sub(failed) < crate::model::RETRY_BACKOFF_S)
        {
            return None;
        }
        Some(AcEdgeWrite {
            tier: pending.tier,
            turbo: pending.turbo,
        })
    }
    /// Consume on success; on failure keep pending, arm 60 s retry and rate-limit warning.
    pub fn note_result(&mut self, ok: bool, now: u64) -> Option<String> {
        if ok {
            self.pending = None;
            self.warn_at = None;
            self.fail_at = None;
            return None;
        }
        self.fail_at = Some(now);
        let due = self
            .warn_at
            .is_none_or(|at| now.saturating_sub(at) >= crate::model::RETRY_BACKOFF_S);
        if due {
            self.warn_at = Some(now);
            Some(AC_EDGE_WARN.to_owned())
        } else {
            None
        }
    }
}
/// `cpu` + non-empty all-digits; excludes `cpufreq`/`cpuidle` and other names.
pub fn cpu_index(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("cpu")?;
    if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
        Some(rest)
    } else {
        None
    }
}
pub fn discover_epp_nodes<B: Backend>(backend: &mut B, cpu_root: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in backend.list(cpu_root) {
        let Some(_) = cpu_index(&entry) else {
            continue;
        };
        let path = format!("{cpu_root}/{entry}/{EPP_REL}");
        if backend.exists(&path) {
            out.push((entry, path));
        }
    }
    out
}
/// Doctor check name for the cpuN lever preference nodes.
pub const CHECK_NAME: &str = "epp";
/// Read-only doctor check: all present cpuN nodes hold one valid lever value.
pub fn all_nodes_consistent<B: Backend>(backend: &mut B) -> bool {
    let nodes = discover_epp_nodes(backend, CPU_ROOT);
    let mut seen: Option<String> = None;
    for (_, path) in nodes {
        let Ok(raw) = backend.read(&path) else {
            return false;
        };
        let value = raw.trim().to_string();
        if !matches!(value.as_str(), EPP_PERFORMANCE | EPP_BALANCE | EPP_POWER) {
            return false;
        }
        match &seen {
            Some(first) if *first != value => return false,
            Some(_) => {}
            None => seen = Some(value),
        }
    }
    true
}
/// Write only nodes whose current value differs; no cpuN nodes is a no-op.
pub fn write_epp_desired<B: Backend>(
    backend: &mut B,
    cpu_root: &str,
    desired: &str,
) -> Result<usize, String> {
    if !matches!(desired, EPP_PERFORMANCE | EPP_BALANCE | EPP_POWER) {
        return Err(format!("invalid epp value '{desired}'"));
    }
    let nodes = discover_epp_nodes(backend, cpu_root);
    let mut written = 0usize;
    for (_, path) in nodes {
        let current = backend.read(&path).ok();
        if current.as_deref().map(str::trim) == Some(desired) {
            continue;
        }
        backend.write(&path, &format!("{desired}\n"))?;
        written += 1;
    }
    Ok(written)
}
